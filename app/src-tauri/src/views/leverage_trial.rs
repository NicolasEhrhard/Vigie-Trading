//! The two other views of the margin page (PLAN-17): « Prévoir », what could happen to the
//! account, and « Atelier », what a change of its positions would do. A trial is never kept and
//! nothing is ever sent to the broker: the only calls read a market the person looks for.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::leverage::{leverage_at, LeverageAccount};
use super::leverage_chart::keep_daily;
use super::leverage_margin::{close_out_of, is_option, kept_of, stakes_of, standing_name, Kept};
use crate::broker::catalogue::IG_CONNECTION;
use crate::broker::ig::Ig;
use crate::broker::model::LevFound;
use crate::db::leverage::{self, LevInstrument, LevPrice};
use crate::db::{margin, Db};
use crate::domain::leverage::Side;
use crate::domain::margin::{self as risk, Limits, Stake, Year};
use crate::domain::trial::{self, Family, Outcome, Way};
use crate::error::{AppError, ErrorLog};
use crate::ig::{IgClient, SOURCE};
use crate::state::AppState;

/// The most a position can be made bigger, in percent of its size.
const MOST: f64 = 200.0;
/// The markets a search gives back.
const FOUND: usize = 30;

/// What the person tries. An empty one is the account as it is.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Trial {
    /// The percent of its size each position keeps, by its code; the others are whole.
    pub kept: HashMap<String, f64>,
    pub added: Option<Added>,
}

/// One more position.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Added {
    pub epic: String,
    pub side: String,
    pub size: Option<f64>,
    pub stop: Option<f64>,
    /// It is part of the trial; otherwise only its biggest size is looked for.
    pub included: bool,
}

/// Where an account stands, as it is or as it is tried.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stand {
    pub positions: usize,
    pub without_stop: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cushion: Option<f64>,
    pub margin: f64,
    pub margin_share: f64,
    pub available: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_stops: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_stop: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movement: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bad_day: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    /// In the order of the limits: `UNSET`, `KEPT`, `OVER` or `UNSURE`.
    pub standings: [&'static str; 4],
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TriedPosition {
    pub deal_id: String,
    pub name: String,
    pub side: String,
    pub size: f64,
}

/// The market of the position to add, and what it allows.
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AddedMarket {
    pub epic: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// What the size asked would weigh, and the margin it would hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    /// Too few sessions are kept to replay it.
    pub short_history: bool,
    /// Why it cannot be tried: `OPTION`, `PRICE`, `CURRENCY`, `RULES`, `STOP`, `SIZE` or `SMALL`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub biggest: Option<f64>,
    /// Why there is no biggest size: `NO_LIMIT`, `OVER` (the limits are exceeded without it) or
    /// `NONE`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_biggest: Option<&'static str>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KnownMarket {
    pub epic: String,
    pub name: String,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Workshop {
    pub positions: Vec<TriedPosition>,
    pub markets: Vec<KnownMarket>,
    pub now: Stand,
    pub trial: Stand,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<AddedMarket>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MonthView {
    /// The chances, in percent; the first is absent when the broker declares no threshold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closing: Option<f64>,
    pub empty: f64,
    pub bands: Vec<[f64; 5]>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplayView {
    pub days: Vec<f64>,
    pub edge: f64,
    pub bad_day: f64,
    pub worst_day: f64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrisisMove {
    pub family: &'static str,
    pub percent: f64,
    /// The one Vigie starts from.
    pub start: f64,
    /// `start` is the move of a real day.
    pub real: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrisisView {
    pub code: &'static str,
    pub effect: f64,
    pub capital: f64,
    /// `HOLDS`, `EMPTY`, `CLOSING` or `RUINED`.
    pub outcome: &'static str,
    pub moves: Vec<CrisisMove>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    pub positions: usize,
    pub capital: f64,
    /// Where the broker starts closing, for the margin of today.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    /// Absent when the history of a market is too short, with `replay`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<MonthView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay: Option<ReplayView>,
    pub crises: Vec<CrisisView>,
    /// The families of the positions, whose moves matter here.
    pub families: Vec<&'static str>,
    pub markets: Vec<KnownMarket>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CourseView {
    pub max: f64,
    pub capital: f64,
    /// The loss and the margin at evenly spaced moves, from none to `max`.
    pub points: Vec<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closing: Option<f64>,
}

/// The market of an added position, as it is known.
#[derive(Debug)]
struct Market {
    name: String,
    price: Option<LevPrice>,
}

/// An account whose risk can be worked out, and what is kept beside it.
#[derive(Debug)]
struct Desk {
    account: LeverageAccount,
    kept: Kept,
    stakes: Vec<Stake>,
    /// The rates of every position are known.
    rated: bool,
    capital: f64,
    added: Option<Market>,
    known: Vec<KnownMarket>,
}

/// The added position once checked.
struct Candidate {
    market: String,
    side: Side,
    price: f64,
    contract: f64,
    stop: Option<f64>,
}

impl Candidate {
    fn stake(&self, size: f64) -> Stake {
        let exposure = self.price * size * self.contract;
        Stake {
            market: self.market.clone(),
            side: self.side,
            exposure,
            margin: 0.0,
            stop: self
                .stop
                .and_then(|stop| risk::stop_of(self.side, self.price, stop, exposure)),
        }
    }
}

impl Desk {
    fn kept_by(&self, trial: &Trial) -> Vec<f64> {
        self.account
            .positions
            .iter()
            .map(|position| match trial.kept.get(&position.deal_id) {
                Some(percent) if percent.is_finite() => percent.clamp(0.0, MOST),
                _ => 100.0,
            })
            .collect()
    }

    /// The positions with other sizes, and one more. The margin of a position follows its size,
    /// from the one the broker holds today, and the band its market then falls in. `None` when a
    /// size is beyond every band.
    fn tried(&self, kept: &[f64], added: Option<(&Candidate, f64)>) -> Option<Vec<Stake>> {
        let positions = &self.account.positions;
        let size = |epic: &str, kept: &dyn Fn(usize) -> f64| -> f64 {
            positions
                .iter()
                .enumerate()
                .filter(|(_, position)| position.epic == epic)
                .map(|(index, position)| position.size.abs() * kept(index))
                .sum()
        };
        let after = |epic: &str| {
            let more = added.filter(|(candidate, _)| candidate.market == epic);
            size(epic, &|index| kept[index] / 100.0) + more.map_or(0.0, |(_, size)| size)
        };
        let rate = |epic: &str, size: f64| risk::rate_of(size, &self.kept.rules.get(epic)?.bands);
        let mut stakes = Vec::new();
        for (stake, kept) in self.stakes.iter().zip(kept) {
            if *kept <= 0.0 {
                continue;
            }
            let mut stake = stake.resized(kept / 100.0);
            if self.rated {
                let before = rate(&stake.market, size(&stake.market, &|_| 1.0))?;
                if before > 0.0 {
                    stake.margin *= rate(&stake.market, after(&stake.market))? / before;
                }
            }
            stakes.push(stake);
        }
        if let Some((candidate, size)) = added {
            let mut stake = candidate.stake(size);
            stake.margin =
                stake.exposure * rate(&candidate.market, after(&candidate.market))? / 100.0;
            stakes.push(stake);
        }
        Some(stakes)
    }

    /// The year of the markets held, with the added one or not.
    fn year(&self, added: Option<&str>) -> Option<Year> {
        let closes = self
            .kept
            .closes
            .iter()
            .filter(|(epic, _)| {
                Some(epic.as_str()) == added
                    || self.stakes.iter().any(|stake| stake.market == **epic)
            })
            .map(|(epic, closes)| (epic.clone(), closes.clone()))
            .collect();
        risk::year_of(&closes)
    }

    fn stand(&self, stakes: &[Stake], year: Option<&Year>) -> Stand {
        let (capital, close_out) = (self.capital, self.kept.close_out);
        let measures = risk::measure(stakes, capital, close_out);
        let margin: f64 = stakes.iter().map(|stake| stake.margin).sum();
        Stand {
            positions: stakes.len(),
            without_stop: measures.without_stop,
            cushion: close_out.map(|part| capital - margin * part / 100.0),
            margin,
            margin_share: measures.margin,
            available: capital - margin,
            all_stops: measures.all_stops,
            one_stop: measures.one_stop,
            movement: measures.movement,
            bad_day: year
                .and_then(|year| year.replay(stakes))
                .map(|replay| replay.bad_day),
            chance: year
                .zip(close_out)
                .and_then(|(year, part)| year.chance_of_closing(stakes, capital, part)),
            standings: risk::judge(&measures, &self.kept.limits).map(standing_name),
        }
    }

    /// The added position, or what keeps it from being tried.
    fn candidate(&self, asked: &Added) -> Result<Candidate, &'static str> {
        let epic = &asked.epic;
        if is_option(self.kept.kinds.get(epic)) {
            return Err("OPTION");
        }
        let side = Side::of(&asked.side).ok_or("RULES")?;
        let price = self
            .added
            .as_ref()
            .and_then(|market| market.price.as_ref())
            .and_then(|price| match side {
                Side::Buy => price.bid,
                Side::Sell => price.offer,
            })
            .filter(|price| *price > 0.0)
            .ok_or("PRICE")?;
        let rules = self.kept.rules.get(epic).ok_or("RULES")?;
        // A market held says its own worth of a point: the gains of the broker confirmed it.
        let held = self
            .account
            .positions
            .iter()
            .find(|position| position.epic == *epic)
            .and_then(|position| Some(position.exposure? / position.price? / position.size.abs()));
        if held.is_none() && rules.currency.as_deref() != Some(self.account.currency.as_str()) {
            return Err(if rules.currency.is_some() {
                "CURRENCY"
            } else {
                "RULES"
            });
        }
        let contract = held.or(rules.contract_size).ok_or("RULES")?;
        if rules.bands.is_empty() || rules.bands.iter().all(|band| band.rate <= 0.0) {
            return Err("RULES");
        }
        if let Some(stop) = asked.stop {
            if stop.is_nan() || stop <= 0.0 || risk::stop_of(side, price, stop, 1.0).is_none() {
                return Err("STOP");
            }
        }
        Ok(Candidate {
            market: epic.clone(),
            side,
            price,
            contract,
            stop: asked.stop,
        })
    }

    fn sized(&self, asked: &Added) -> Result<(Candidate, f64), &'static str> {
        let candidate = self.candidate(asked)?;
        let size = asked
            .size
            .filter(|size| size.is_finite() && *size > 0.0)
            .ok_or("SIZE")?;
        let smallest = self.kept.rules[&asked.epic].min_size;
        if smallest.is_some_and(|smallest| size < smallest) {
            return Err("SMALL");
        }
        Ok((candidate, size))
    }

    /// The positions of a trial. An added position that cannot be tried is left out.
    fn stakes_of(&self, trial: &Trial) -> Vec<Stake> {
        let kept = self.kept_by(trial);
        let added = trial
            .added
            .as_ref()
            .filter(|added| added.included)
            .and_then(|added| self.sized(added).ok());
        let with = added
            .as_ref()
            .and_then(|(candidate, size)| self.tried(&kept, Some((candidate, *size))));
        with.or_else(|| self.tried(&kept, None))
            .unwrap_or_else(|| self.resized(&kept))
    }

    /// The same without the bands, when a size is beyond them.
    fn resized(&self, kept: &[f64]) -> Vec<Stake> {
        self.stakes
            .iter()
            .zip(kept)
            .filter(|(_, kept)| **kept > 0.0)
            .map(|(stake, kept)| stake.resized(kept / 100.0))
            .collect()
    }

    fn added_market(&self, trial: &Trial, asked: &Added) -> Option<AddedMarket> {
        let market = self.added.as_ref()?;
        let rules = self.kept.rules.get(&asked.epic);
        let kept = self.kept_by(trial);
        let (biggest, no_biggest) = match self.candidate(asked) {
            Ok(candidate) => match self.biggest(&kept, &candidate) {
                Ok(size) => (Some(size), None),
                Err(why) => (None, Some(why)),
            },
            Err(_) => (None, None),
        };
        let stake = self.sized(asked).and_then(|(candidate, size)| {
            // The added position is the last one.
            self.tried(&kept, Some((&candidate, size)))
                .and_then(|mut stakes| stakes.pop())
                .ok_or("RULES")
        });
        Some(AddedMarket {
            epic: asked.epic.clone(),
            name: market.name.clone(),
            price: market.price.as_ref().and_then(|price| {
                if Side::of(&asked.side) == Some(Side::Sell) {
                    price.offer
                } else {
                    price.bid
                }
            }),
            as_of: market.price.as_ref().map(|price| price.as_of),
            min_size: rules.and_then(|rules| rules.min_size),
            currency: rules.and_then(|rules| rules.currency.clone()),
            short_history: self.year(Some(&asked.epic)).is_none(),
            exposure: stake.as_ref().ok().map(|stake| stake.exposure),
            margin: stake.as_ref().ok().map(|stake| stake.margin),
            problem: stake.err(),
            biggest,
            no_biggest,
        })
    }

    /// The biggest size that exceeds no limit, and that the account can pay for.
    fn biggest(&self, kept: &[f64], candidate: &Candidate) -> Result<f64, &'static str> {
        let limits = &self.kept.limits;
        if *limits == Limits::default() {
            return Err("NO_LIMIT");
        }
        let fits = |stakes: Option<Vec<Stake>>| {
            stakes.is_some_and(|stakes| {
                let margin: f64 = stakes.iter().map(|stake| stake.margin).sum();
                margin <= self.capital
                    && trial::exceeded(&stakes, self.capital, self.kept.close_out, limits) == 0
            })
        };
        if !fits(self.tried(kept, None)) {
            return Err("OVER");
        }
        let smallest = self.kept.rules[&candidate.market].min_size;
        trial::biggest(smallest, |size| {
            fits(self.tried(kept, Some((candidate, size))))
        })
        .ok_or("NONE")
    }
}

/// `Invalid` when the account cannot be worked on: the page does not offer it then.
async fn desk_of(
    db: &Db,
    connection: &str,
    account: &str,
    trial: &Trial,
    now: i64,
) -> Result<Desk, AppError> {
    let account = leverage_at(db, connection)
        .await?
        .accounts
        .into_iter()
        .find(|one| one.id == account)
        .ok_or_else(|| AppError::Invalid("compte inconnu".into()))?;
    let mut epics: Vec<String> = account
        .positions
        .iter()
        .map(|position| position.epic.clone())
        .collect();
    let asked = trial.added.as_ref().map(|added| added.epic.clone());
    epics.extend(asked.clone());
    epics.sort();
    epics.dedup();
    let (id, connection) = (account.id.clone(), connection.to_owned());
    let (kept, added, known) = db
        .call(move |conn| {
            let close_out = close_out_of(conn, &connection)?;
            let kept = kept_of(conn, &id, &epics, close_out, now)?;
            let added = match asked {
                Some(epic) => match leverage::instrument_of(conn, &epic)? {
                    Some(market) => Some(Market {
                        name: market.name,
                        price: leverage::price_of(conn, &epic)?,
                    }),
                    None => None,
                },
                None => None,
            };
            let known = margin::markets_known(conn)?
                .into_iter()
                .map(|(epic, name)| KnownMarket { epic, name })
                .collect();
            Ok((kept, added, known))
        })
        .await?;
    let impossible = || AppError::Invalid("calcul du risque impossible".into());
    let capital = account
        .capital
        .filter(|capital| *capital > 0.0)
        .ok_or_else(impossible)?;
    let (stakes, about) = if account.positions.is_empty() {
        (Vec::new(), Some(false))
    } else {
        stakes_of(&account, &kept).map_err(|_| impossible())?
    };
    Ok(Desk {
        rated: about.is_some(),
        account,
        kept,
        stakes,
        capital,
        added,
        known,
    })
}

async fn workshop_at(
    db: &Db,
    connection: &str,
    account: &str,
    trial: &Trial,
    now: i64,
) -> Result<Workshop, AppError> {
    let desk = desk_of(db, connection, account, trial, now).await?;
    let included = trial.added.as_ref().filter(|added| added.included);
    let year = desk.year(None);
    let tried = desk.stakes_of(trial);
    let with = included
        .filter(|added| tried.iter().any(|stake| stake.market == added.epic))
        .map(|added| desk.year(Some(&added.epic)));
    Ok(Workshop {
        positions: desk
            .account
            .positions
            .iter()
            .map(|position| TriedPosition {
                deal_id: position.deal_id.clone(),
                name: position.name.clone(),
                side: position.side.clone(),
                size: position.size.abs(),
            })
            .collect(),
        now: desk.stand(&desk.stakes, year.as_ref()),
        trial: desk.stand(&tried, with.unwrap_or(year).as_ref()),
        added: trial
            .added
            .as_ref()
            .and_then(|added| desk.added_market(trial, added)),
        markets: desk.known,
    })
}

async fn forecast_at(
    db: &Db,
    connection: &str,
    account: &str,
    trial: &Trial,
    now: i64,
) -> Result<Forecast, AppError> {
    let desk = desk_of(db, connection, account, trial, now).await?;
    let crises = db.call(|conn| margin::crises_of(conn)).await?;
    let stakes = desk.stakes_of(trial);
    let (capital, close_out) = (desk.capital, desk.kept.close_out);
    let year = desk.year(trial.added.as_ref().and_then(|added| {
        stakes
            .iter()
            .any(|stake| stake.market == added.epic)
            .then_some(added.epic.as_str())
    }));
    let families: Vec<Family> = stakes
        .iter()
        .map(|stake| Family::of_kind(desk.kept.kinds.get(&stake.market).map(String::as_str)))
        .collect();
    let mut markets: Vec<KnownMarket> = Vec::new();
    for stake in &stakes {
        if markets.iter().any(|market| market.epic == stake.market) {
            continue;
        }
        let held = desk
            .account
            .positions
            .iter()
            .find(|position| position.epic == stake.market)
            .map(|position| position.name.clone());
        markets.push(KnownMarket {
            epic: stake.market.clone(),
            name: held
                .or_else(|| desk.added.as_ref().map(|market| market.name.clone()))
                .unwrap_or_default(),
        });
    }
    let margin: f64 = stakes.iter().map(|stake| stake.margin).sum();
    Ok(Forecast {
        positions: stakes.len(),
        capital,
        threshold: close_out.map(|part| margin * part / 100.0),
        month: year
            .as_ref()
            .and_then(|year| year.months(&stakes, capital, close_out))
            .map(|months| MonthView {
                closing: close_out.map(|_| months.closing),
                empty: months.empty,
                bands: months.bands,
            }),
        replay: year
            .as_ref()
            .and_then(|year| year.replay(&stakes))
            .map(|replay| ReplayView {
                days: replay.days,
                edge: replay.edge,
                bad_day: replay.bad_day,
                worst_day: replay.worst_day,
            }),
        crises: crises
            .iter()
            .zip(trial::CRISES)
            .map(|(crisis, start)| {
                let (effect, outcome) =
                    trial::crisis(&stakes, &families, capital, close_out, &crisis.moves);
                CrisisView {
                    code: crisis.code,
                    effect,
                    capital: capital + effect,
                    outcome: match outcome {
                        Outcome::Holds => "HOLDS",
                        Outcome::Empty => "EMPTY",
                        Outcome::Closing => "CLOSING",
                        Outcome::Ruined => "RUINED",
                    },
                    moves: Family::ALL
                        .iter()
                        .enumerate()
                        .map(|(place, family)| CrisisMove {
                            family: family.code(),
                            percent: crisis.moves[place],
                            start: start.moves[place],
                            real: crisis.real == Some(*family),
                        })
                        .collect(),
                }
            })
            .collect(),
        families: Family::ALL
            .iter()
            .filter(|family| families.contains(family))
            .map(|family| family.code())
            .collect(),
        markets,
    })
}

async fn moves_at(
    db: &Db,
    connection: &str,
    account: &str,
    trial: &Trial,
    way: Way<'_>,
    now: i64,
) -> Result<CourseView, AppError> {
    let desk = desk_of(db, connection, account, trial, now).await?;
    let stakes = desk.stakes_of(trial);
    let course = trial::course(&stakes, desk.capital, desk.kept.close_out, &way);
    Ok(CourseView {
        max: course.max,
        capital: desk.capital,
        points: course.points,
        empty: course.empty,
        closing: course.closing,
    })
}

/// The percent of each position to keep, by its code; `None` when nothing is enough.
async fn lighten_at(
    db: &Db,
    connection: &str,
    account: &str,
    trial: &Trial,
    now: i64,
) -> Result<Option<HashMap<String, f64>>, AppError> {
    let desk = desk_of(db, connection, account, trial, now).await?;
    let added = trial
        .added
        .as_ref()
        .filter(|added| added.included)
        .and_then(|added| desk.sized(added).ok());
    let exposures: Vec<f64> = desk.stakes.iter().map(|stake| stake.exposure).collect();
    let kept = trial::lighten(
        &desk.kept_by(trial),
        &exposures,
        desk.capital,
        desk.kept.close_out,
        &desk.kept.limits,
        |kept| desk.tried(kept, added.as_ref().map(|(one, size)| (one, *size))),
    );
    Ok(kept.map(|kept| {
        desk.account
            .positions
            .iter()
            .map(|position| position.deal_id.clone())
            .zip(kept)
            .collect()
    }))
}

/// Reads a market the person chose: what it asks, its price, and its year.
async fn read_market(
    db: &Db,
    errors: &ErrorLog,
    client: &Arc<IgClient>,
    epic: &str,
    now: i64,
) -> Result<(), AppError> {
    let market = Ig { client }
        .market(epic)
        .await?
        .ok_or_else(|| AppError::Invalid("Ton courtier ne donne plus ce marché.".into()))?;
    let code = epic.to_owned();
    db.call(move |conn| {
        let tx = conn.unchecked_transaction()?;
        leverage::upsert_instrument(
            &tx,
            &LevInstrument {
                epic: code.clone(),
                name: market.name.clone(),
                kind: market.kind.clone(),
                currency: market.rules.currency.clone(),
            },
            now,
        )?;
        leverage::upsert_price(
            &tx,
            &LevPrice {
                epic: code.clone(),
                bid: market.quote.bid,
                offer: market.quote.offer,
                status: market.quote.status.clone(),
                as_of: now,
                day_change: market.quote.day_change,
            },
        )?;
        margin::write_rules(&tx, &code, &market.rules.kept(), now)?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    // Without its year, the market can still be tried: the page says what is missing.
    if let Err(error) = keep_daily(db, errors, client, &[epic.to_owned()], now).await {
        errors
            .record_error(SOURCE, "prices-history", &error.to_string())
            .await;
    }
    Ok(())
}

fn client_of(state: &AppState, connection: &str) -> Result<Arc<IgClient>, AppError> {
    if connection != IG_CONNECTION {
        return Err(AppError::Invalid(format!(
            "connexion inconnue : {connection}"
        )));
    }
    state
        .ig
        .client()
        .ok_or_else(|| AppError::Invalid("Ton courtier n'est pas connecté.".into()))
}

#[tauri::command]
pub async fn leverage_workshop(
    state: State<'_, AppState>,
    connection: String,
    account: String,
    trial: Trial,
) -> Result<Workshop, AppError> {
    let now = Utc::now().timestamp();
    workshop_at(&state.db, &connection, &account, &trial, now).await
}

#[tauri::command]
pub async fn leverage_forecast(
    state: State<'_, AppState>,
    connection: String,
    account: String,
    trial: Trial,
) -> Result<Forecast, AppError> {
    let now = Utc::now().timestamp();
    forecast_at(&state.db, &connection, &account, &trial, now).await
}

/// The account all along a move against it, of one market or of all.
#[tauri::command]
pub async fn leverage_moves(
    state: State<'_, AppState>,
    connection: String,
    account: String,
    trial: Trial,
    market: Option<String>,
    stops: bool,
    raised: bool,
) -> Result<CourseView, AppError> {
    let way = Way {
        market: market.as_deref(),
        stops,
        raised,
    };
    let now = Utc::now().timestamp();
    moves_at(&state.db, &connection, &account, &trial, way, now).await
}

#[tauri::command]
pub async fn leverage_lighten(
    state: State<'_, AppState>,
    connection: String,
    account: String,
    trial: Trial,
) -> Result<Option<HashMap<String, f64>>, AppError> {
    let now = Utc::now().timestamp();
    lighten_at(&state.db, &connection, &account, &trial, now).await
}

/// Writes a move of a crisis, in percent, or gives it back the one Vigie starts from.
#[tauri::command]
pub async fn leverage_crisis_save(
    state: State<'_, AppState>,
    crisis: String,
    family: String,
    value: Option<f64>,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| margin::set_crisis(conn, &crisis, &family, value))
        .await
}

/// The markets whose name holds what the person typed (PLAN-17 D16). Options are left out: they
/// cannot be tried.
#[tauri::command]
pub async fn leverage_search(
    state: State<'_, AppState>,
    connection: String,
    text: String,
) -> Result<Vec<LevFound>, AppError> {
    if !(2..=60).contains(&text.trim().chars().count()) {
        return Err(AppError::Invalid("Écris au moins deux lettres.".into()));
    }
    let client = client_of(&state, &connection)?;
    let mut found = Ig { client: &client }.search(&text).await?;
    found.retain(|market| !is_option(market.kind.as_ref()));
    found.truncate(FOUND);
    Ok(found)
}

/// Reads a market again before it is tried.
#[tauri::command]
pub async fn leverage_market_read(
    state: State<'_, AppState>,
    connection: String,
    epic: String,
) -> Result<(), AppError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if epic.is_empty() || !epic.chars().all(plain) {
        return Err(AppError::Invalid("marché inconnu".into()));
    }
    let client = client_of(&state, &connection)?;
    let now = Utc::now().timestamp();
    read_market(&state.db, &state.errors, &client, &epic, now).await
}

#[cfg(test)]
mod tests {
    use super::super::leverage_margin::tests::{whole_base, NOW};
    use super::*;
    use crate::ig::faux_serveur::{FauxServeur, Reply};
    use crate::ig::{Credentials, Settings};

    fn client(server: &FauxServeur) -> IgClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        IgClient::with_settings(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            &server.url,
            Credentials {
                api_key: "CLE-FICTIVE".into(),
                identifier: "identifiant-fictif".into(),
                password: "mot-de-passe-fictif".into(),
                account: None,
            },
            Settings {
                calls_per_minute: 1000,
                quota_wait: std::time::Duration::from_millis(1),
            },
        )
    }

    fn trial(kept: &[(&str, f64)], added: Option<Added>) -> Trial {
        Trial {
            kept: kept
                .iter()
                .map(|(id, part)| ((*id).into(), *part))
                .collect(),
            added,
        }
    }

    fn added(epic: &str, side: &str, size: f64, stop: Option<f64>) -> Added {
        Added {
            epic: epic.into(),
            side: side.into(),
            size: Some(size),
            stop,
            included: true,
        }
    }

    async fn workshop(db: &Db, trial: &Trial) -> Workshop {
        workshop_at(db, "ig", "ig:A", trial, NOW).await.unwrap()
    }

    #[tokio::test]
    async fn an_empty_trial_is_the_account_and_a_smaller_position_frees_its_margin() {
        let db = whole_base(9_000.0).await;
        let same = workshop(&db, &Trial::default()).await;
        assert_eq!(same.now, same.trial);
        assert_eq!(same.positions.len(), 4);
        let shown = super::super::leverage_margin::margin_at(&db, "ig", NOW)
            .await
            .unwrap();
        let shown = &shown.accounts[0];
        assert_eq!(same.now.cushion, shown.cushion);
        assert_eq!(same.now.chance, shown.risk.as_ref().unwrap().chance);
        // A holds 760 of margin: half of it is freed, and D closed.
        let less = workshop(&db, &trial(&[("A", 50.0), ("D", 0.0)], None))
            .await
            .trial;
        assert!((same.now.margin - less.margin - 380.0 - 400.0).abs() < 1e-6);
        assert_eq!((less.positions, less.without_stop), (3, 0));
        // What is written beyond the bounds is brought back to them.
        let wild = workshop(&db, &trial(&[("A", 900.0), ("B", f64::NAN)], None)).await;
        assert!((wild.trial.margin - wild.now.margin - 760.0).abs() < 1e-6);
    }

    #[tokio::test]
    async fn a_position_more_takes_its_margin_and_its_biggest_size_keeps_the_limits() {
        let db = whole_base(9_000.0).await;
        let asked = added("A", "BUY", 1.0, Some(7_500.0));
        let one = workshop(&db, &trial(&[], Some(asked.clone()))).await;
        assert!((one.trial.margin - one.now.margin - 380.0).abs() < 1e-6);
        let market = one.added.unwrap();
        assert_eq!((market.problem, market.no_biggest), (None, None));
        assert_eq!(
            (market.exposure, market.margin),
            (Some(7_600.0), Some(380.0))
        );
        let biggest = market.biggest.unwrap();
        for (size, over) in [(biggest, false), (biggest + 0.01, true)] {
            let tried = trial(&[], Some(added("A", "BUY", size, Some(7_500.0))));
            let standings = workshop(&db, &tried).await.trial.standings;
            assert_eq!(standings.contains(&"OVER"), over, "{size} {standings:?}");
        }
        // Not included: its biggest size is told, and the account stays as it is.
        let apart = Added {
            included: false,
            ..asked
        };
        let one = workshop(&db, &trial(&[], Some(apart))).await;
        assert_eq!(one.now, one.trial);
        assert!(one.added.unwrap().biggest.is_some());
        // Over the limits without it, or no limit at all.
        let tight = whole_base(3_000.0).await;
        let asked = trial(&[], Some(added("A", "BUY", 1.0, None)));
        let why = workshop(&tight, &asked).await.added.unwrap().no_biggest;
        assert_eq!(why, Some("OVER"));
        db.call(|conn| Ok(conn.execute("DELETE FROM lev_limits", [])?))
            .await
            .unwrap();
        let why = workshop(&db, &asked).await.added.unwrap().no_biggest;
        assert_eq!(why, Some("NO_LIMIT"));
    }

    #[tokio::test]
    async fn a_position_that_cannot_be_tried_says_why_and_is_left_out() {
        let db = whole_base(9_000.0).await;
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO lev_instruments VALUES('USD', 'Marché en dollars', 'INDICES', 'USD', 1),
                   ('OPT', 'Option', 'OPT_INDICES', 'EUR', 1), ('VIDE', 'Sans cours', NULL, 'EUR', 1),
                   ('NEUF', 'Marché neuf', 'SHARES', 'EUR', 1);
                 INSERT INTO lev_prices(epic, bid, offer, as_of) VALUES('USD', 10, 11, 1), ('OPT', 10, 11, 1),
                   ('NEUF', 100, 101, 1);
                 INSERT INTO lev_market_rules VALUES('USD', '[[0.0,null,5.0]]', 1, 1, 1, 'USD'),
                   ('OPT', '[[0.0,null,5.0]]', 1, 1, 1, 'EUR'), ('VIDE', '[[0.0,null,5.0]]', 1, 1, 1, 'EUR'),
                   ('NEUF', '[[0.0,10.0,20.0]]', 1, 1, 2, 'EUR');",
            )?;
            Ok(())
        })
        .await
        .unwrap();
        for (asked, why) in [
            (added("USD", "BUY", 1.0, None), Some("CURRENCY")),
            (added("OPT", "BUY", 1.0, None), Some("OPTION")),
            (added("VIDE", "BUY", 1.0, None), Some("PRICE")),
            (added("A", "BUY", 1.0, Some(7_700.0)), Some("STOP")),
            (added("A", "SELL", 1.0, Some(7_500.0)), Some("STOP")),
            (added("A", "BUY", 0.0, None), Some("SIZE")),
            (added("A", "BUY", 0.001, None), Some("SMALL")),
            // Beyond the last band.
            (added("NEUF", "BUY", 11.0, None), Some("RULES")),
            (added("NEUF", "BUY", 1.0, None), None),
        ] {
            let epic = asked.epic.clone();
            let one = workshop(&db, &trial(&[], Some(asked))).await;
            assert_eq!(one.added.unwrap().problem, why, "{epic}");
            assert_eq!(one.now == one.trial, why.is_some(), "{epic}");
        }
        // Two points a unit: 200 of exposure at 20 %. Its year is not known.
        let one = workshop(&db, &trial(&[], Some(added("NEUF", "BUY", 1.0, None)))).await;
        assert!((one.trial.margin - one.now.margin - 40.0).abs() < 1e-6);
        assert!(one.added.unwrap().short_history);
        assert!(one.now.chance.is_some() && one.trial.chance.is_none());
        // A market never read is not one that can be tried.
        let one = workshop(&db, &trial(&[], Some(added("ZZZ", "BUY", 1.0, None)))).await;
        assert!(one.added.is_none() && one.now == one.trial);
    }

    #[tokio::test]
    async fn an_account_without_a_position_can_try_one() {
        let db = whole_base(9_000.0).await;
        db.call(|conn| {
            conn.execute_batch(
                "DELETE FROM lev_positions;
                 UPDATE lev_balances SET deposit = 0, profit_loss = 0, balance = 9000;",
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let one = workshop(&db, &trial(&[], Some(added("A", "BUY", 1.0, None)))).await;
        assert_eq!((one.now.positions, one.now.margin), (0, 0.0));
        assert!((one.trial.margin - 380.0).abs() < 1e-6);
        assert!(one.trial.chance.is_some());
        let forecast = forecast_at(&db, "ig", "ig:A", &Trial::default(), NOW)
            .await
            .unwrap();
        assert_eq!(forecast.positions, 0);
        assert!(forecast.month.is_none() && forecast.replay.is_none());
    }

    #[tokio::test]
    async fn the_forecast_holds_together_and_a_crisis_can_be_changed() {
        let db = whole_base(3_000.0).await;
        let read = || async {
            forecast_at(&db, "ig", "ig:A", &Trial::default(), NOW)
                .await
                .unwrap()
        };
        let first = read().await;
        let month = first.month.unwrap();
        let now = workshop(&db, &Trial::default()).await.now;
        assert_eq!(month.closing, now.chance);
        assert!(month.empty >= month.closing.unwrap());
        assert_eq!(first.replay.unwrap().days.len(), 250);
        assert_eq!(first.markets.len(), 4);
        // Every invented market is an index here: 12 % of what is bought, less what is sold.
        assert_eq!(first.families, ["INDEX"]);
        let expected = -(15_200.0 + 4_648.0 + 4_000.0 - 10_950.0) * 0.12;
        assert!((first.crises[0].effect - expected).abs() < 1e-6);
        db.call(|conn| margin::set_crisis(conn, "CRASH", "INDEX", Some(-6.0)))
            .await
            .unwrap();
        let changed = read().await;
        assert!((changed.crises[0].effect - expected / 2.0).abs() < 1e-6);
        assert_eq!(
            (
                changed.crises[0].moves[0].percent,
                changed.crises[0].moves[0].start
            ),
            (-6.0, -12.0)
        );
        let course = moves_at(&db, "ig", "ig:A", &Trial::default(), Way::default(), NOW)
            .await
            .unwrap();
        assert!((course.closing.unwrap() - now.movement.unwrap()).abs() <= 0.01);
    }

    #[tokio::test]
    async fn lightening_an_account_brings_it_back_within_its_limits() {
        let db = whole_base(3_000.0).await;
        let kept = lighten_at(&db, "ig", "ig:A", &Trial::default(), NOW)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.len(), 4);
        let after = Trial { kept, added: None };
        let one = workshop(&db, &after).await;
        assert!(one.now.standings.contains(&"OVER"));
        assert!(!one.trial.standings.contains(&"OVER"), "{after:?}");
        assert!(one.trial.positions > 0);
    }

    #[tokio::test]
    async fn a_market_chosen_is_read_with_its_year_and_can_be_tried() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/markets",
            vec![Reply::sample(200, "market-rules.json")],
        );
        let client = Arc::new(client(&server));
        let db = whole_base(9_000.0).await;
        let errors = ErrorLog::new(db.clone(), || {});
        const EPIC: &str = "XX.D.FICTIF.A.IP";
        read_market(&db, &errors, &client, EPIC, NOW).await.unwrap();
        let asked = trial(&[], Some(added(EPIC, "SELL", 1.0, Some(7_700.0))));
        let one = workshop(&db, &asked).await;
        let market = one.added.unwrap();
        assert_eq!((market.problem, market.price), (None, Some(7_601.0)));
        assert_eq!(
            (market.name.as_str(), market.min_size),
            ("Marché fictif A", Some(0.5))
        );
        assert!((one.trial.margin - one.now.margin - 380.05).abs() < 1e-6);
        assert!(one.markets.iter().any(|market| market.epic == EPIC));
        let asked: Vec<_> = server.seen().iter().map(|call| call.path.clone()).collect();
        assert!(asked
            .iter()
            .any(|path| path.ends_with(&format!("/prices/{EPIC}"))));
        // A market the broker does not give is not kept.
        assert!(read_market(&db, &errors, &client, "XX.AUTRE", NOW)
            .await
            .is_err());
        let known = db
            .call(|conn| leverage::instrument_of(conn, "XX.AUTRE"))
            .await;
        assert!(known.unwrap().is_none());
    }

    /// Answers `scripts/etape12.html` with the real calculations on invented positions:
    /// `VIGIE_BANC=1430 cargo test --lib banc_marge -- --ignored`. Listens on this machine only,
    /// and calls no broker: the search finds two invented markets.
    #[tokio::test]
    #[ignore = "serves the page of trial: VIGIE_BANC=<port>"]
    async fn banc_marge() {
        use serde_json::{json, Value};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let port: u16 = std::env::var("VIGIE_BANC").unwrap().parse().unwrap();
        let mut bases = HashMap::new();
        for (name, balance) in [("calme", 9_000.0), ("tendu", 3_000.0)] {
            let db = whole_base(balance).await;
            db.call(|conn| {
                conn.execute_batch(
                    "UPDATE lev_instruments SET kind = 'CURRENCIES' WHERE epic = 'B';
                     UPDATE lev_instruments SET kind = 'SHARES' WHERE epic = 'C';
                     UPDATE lev_instruments SET kind = 'COMMODITIES' WHERE epic = 'D';",
                )?;
                Ok(())
            })
            .await
            .unwrap();
            bases.insert(name.to_owned(), db);
        }
        let empty = whole_base(9_000.0).await;
        empty
            .call(|conn| {
                conn.execute_batch(
                    "DELETE FROM lev_positions;
                     UPDATE lev_balances SET deposit = 0, profit_loss = 0;",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        bases.insert("vide".into(), empty);
        let short = whole_base(9_000.0).await;
        short
            .call(|conn| Ok(conn.execute("DELETE FROM lev_candles WHERE epic = 'D'", [])?))
            .await
            .unwrap();
        bases.insert("court".into(), short);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .unwrap();
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut read = Vec::new();
            let body = loop {
                let mut part = [0u8; 8192];
                let count = socket.read(&mut part).await.unwrap_or(0);
                read.extend_from_slice(&part[..count]);
                let text = String::from_utf8_lossy(&read).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    if body.len() >= length {
                        break body.to_owned();
                    }
                }
                if count == 0 {
                    break String::new();
                }
            };
            let asked: Value = serde_json::from_str(&body).unwrap_or_default();
            let args = &asked["args"];
            let db = bases
                .get(asked["base"].as_str().unwrap_or("calme"))
                .unwrap_or(&bases["calme"]);
            let trial: Trial = serde_json::from_value(args["trial"].clone()).unwrap_or_default();
            let text = |name: &str| args[name].as_str().unwrap_or_default().to_owned();
            let answer: Result<Value, AppError> = async {
                Ok(match asked["command"].as_str().unwrap_or_default() {
                    "leverage_margin" => {
                        json!(super::super::leverage_margin::margin_at(db, "ig", NOW).await?)
                    }
                    "leverage_workshop" => {
                        json!(workshop_at(db, "ig", "ig:A", &trial, NOW).await?)
                    }
                    "leverage_forecast" => {
                        json!(forecast_at(db, "ig", "ig:A", &trial, NOW).await?)
                    }
                    "leverage_lighten" => json!(lighten_at(db, "ig", "ig:A", &trial, NOW).await?),
                    "leverage_moves" => {
                        let way = Way {
                            market: args["market"].as_str(),
                            stops: args["stops"] == true,
                            raised: args["raised"] == true,
                        };
                        json!(moves_at(db, "ig", "ig:A", &trial, way, NOW).await?)
                    }
                    "leverage_crisis_save" => {
                        let (crisis, family) = (text("crisis"), text("family"));
                        let value = args["value"].as_f64();
                        db.call(move |conn| margin::set_crisis(conn, &crisis, &family, value))
                            .await?;
                        Value::Null
                    }
                    "leverage_limit_save" => {
                        let (kind, value) = (text("kind"), args["value"].as_f64());
                        db.call(move |conn| margin::set_limit(conn, "ig:A", &kind, value))
                            .await?;
                        Value::Null
                    }
                    "leverage_defence_save" => {
                        let (tier, said) = (args["tier"].as_i64().unwrap_or(75), text("text"));
                        db.call(move |conn| margin::set_defence(conn, "ig:A", tier, &said))
                            .await?;
                        Value::Null
                    }
                    "leverage_search" => json!([
                        {"epic": "NEUF", "name": format!("Marché trouvé : {}", text("text"))},
                        {"epic": "USD", "name": "Marché en dollars", "expiry": "MAR-27"},
                    ]),
                    "leverage_market_read" => {
                        let epic = text("epic");
                        db.call(move |conn| {
                            let (name, currency) = match epic.as_str() {
                                "NEUF" => ("Marché neuf", "EUR"),
                                "USD" => ("Marché en dollars", "USD"),
                                _ => return Ok(()),
                            };
                            conn.execute(
                                "INSERT OR IGNORE INTO lev_instruments
                                 VALUES(?1, ?2, 'SHARES', ?3, 1)",
                                [epic.as_str(), name, currency],
                            )?;
                            conn.execute(
                                "INSERT OR IGNORE INTO lev_prices(epic, bid, offer, as_of)
                                 VALUES(?1, 50, 50.2, ?2)",
                                rusqlite::params![epic, NOW],
                            )?;
                            conn.execute(
                                "INSERT OR IGNORE INTO lev_market_rules
                                 VALUES(?1, '[[0.0,null,20.0]]', 1, 1, 1, ?2)",
                                [epic.as_str(), currency],
                            )?;
                            Ok(())
                        })
                        .await?;
                        Value::Null
                    }
                    other => return Err(AppError::Invalid(format!("inconnu : {other}"))),
                })
            }
            .await;
            let answer = match answer {
                Ok(value) => json!({ "ok": value }),
                Err(error) => json!({ "error": error.to_string() }),
            }
            .to_string();
            let reply = format!(
                "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    }
}
