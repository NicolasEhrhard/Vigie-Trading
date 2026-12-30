//! The margin page of a leveraged connection (PLAN-17): per account, what can be lost before its
//! broker starts closing, against the limits the person set, and where the risk comes from.
//!
//! The verdict only comes from the limits of the person. When something Vigie needs is missing or
//! wrong, the figures of the broker stand alone and the reason is told (D15): a wrong
//! calculation would be worse than none.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::State;

use super::leverage::{leverage_at, LeverageAccount};
use crate::broker::catalogue;
use rusqlite::Connection;

use crate::db::margin::Rules;
use crate::db::{connections, leverage, margin, Db};
use crate::domain::leverage::Side;
use crate::domain::margin::{self as risk, Limits, Stake, Standing, Year};
use crate::error::AppError;
use crate::state::AppState;

/// The margins of the positions are said to be about right when their sum is further than this
/// from the one of the broker, in percent.
const MARGIN_GAP: f64 = 5.0;
/// The days of the curve of the cushion.
const CURVE_DAYS: i64 = 31;

/// A limit of the person, what it is compared to, and how it stands.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitLine {
    /// `MARGIN`, `ALL_STOPS`, `ONE_STOP` or `MOVEMENT`.
    pub kind: &'static str,
    /// Percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// `UNSET`, `KEPT`, `OVER` or `UNSURE`; absent when nothing can be compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standing: Option<&'static str>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RiskPosition {
    pub deal_id: String,
    pub name: String,
    pub epic: String,
    pub side: String,
    /// What it weighs in the bad days of the year, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_loss: Option<f64>,
    /// The distance of the stop, in ordinary sessions of its market.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_days: Option<f64>,
    /// The price where the broker would start closing if this market moved alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub break_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub break_move: Option<f64>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduce: Option<u32>,
    pub close_one: Vec<String>,
    pub close_all: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RiskView {
    pub positions: Vec<RiskPosition>,
    pub without_stop: usize,
    /// The margins of the positions are only about right.
    pub margin_about: bool,
    /// The names of two positions that gain and lose on the same days.
    pub same_bets: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back: Option<BackView>,
    /// The sessions the year is made of; absent when there are too few of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst_day: Option<f64>,
    /// The chance of reaching the threshold within a month, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DefenceLine {
    /// Percent of the capital held as a margin.
    pub tier: f64,
    /// The loss that leads there; zero or less when it is reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loss: Option<f64>,
    pub text: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct CushionPoint {
    pub t: i64,
    /// Percent of the capital.
    pub share: f64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginAccount {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capital: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leverage: Option<f64>,
    pub positions: usize,
    /// The percent of the margin where the broker starts closing, when it declares one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_out: Option<f64>,
    /// What can be lost before that threshold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cushion: Option<f64>,
    pub limits: Vec<LimitLine>,
    /// Why nothing is calculated: `OPTION`, `CURRENCY`, `PRICE`, `GAINS`, `STOP_PASSED` or
    /// `CAPITAL`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<&'static str>,
    /// Absent without a position, or when `blocked` says why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<RiskView>,
    pub defence: Vec<DefenceLine>,
    pub curve: Vec<CushionPoint>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginView {
    pub accounts: Vec<MarginAccount>,
}

/// What is kept beside the account.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub close_out: Option<f64>,
    pub limits: Limits,
    defence: Vec<String>,
    /// The capital and the margin of each day.
    figures: Vec<(i64, f64, f64)>,
    pub rules: HashMap<String, Rules>,
    pub kinds: HashMap<String, String>,
    pub closes: HashMap<String, BTreeMap<NaiveDate, f64>>,
}

/// The options of the broker: what they can lose is bounded by their premium, not by a stop, and
/// their price is not the one of their market. None of this applies to them.
pub(super) fn is_option(kind: Option<&String>) -> bool {
    kind.is_some_and(|kind| {
        ["OPT_", "KNOCKOUTS", "BINARY", "BUNGEE"]
            .iter()
            .any(|start| kind.starts_with(start))
    })
}

/// The positions as the calculations see them, or why they cannot be.
pub(super) fn stakes_of(
    account: &LeverageAccount,
    kept: &Kept,
) -> Result<(Vec<Stake>, Option<bool>), &'static str> {
    let positions = &account.positions;
    if positions
        .iter()
        .any(|position| is_option(kept.kinds.get(&position.epic)))
    {
        return Err("OPTION");
    }
    if positions
        .iter()
        .any(|position| position.currency != account.currency)
    {
        return Err("CURRENCY");
    }
    if account.capital.is_none_or(|capital| capital <= 0.0) {
        return Err("CAPITAL");
    }
    let mut stakes = Vec::new();
    for position in positions {
        let (Some(price), Some(exposure), Some(side)) =
            (position.price, position.exposure, Side::of(&position.side))
        else {
            return Err("PRICE");
        };
        let stop = match position.stop_level {
            Some(level) => Some(risk::stop_of(side, price, level, exposure).ok_or("STOP_PASSED")?),
            None => None,
        };
        stakes.push(Stake {
            market: position.epic.clone(),
            side,
            exposure,
            margin: 0.0,
            stop,
        });
    }
    if account.gains_agree != Some(true) {
        return Err("GAINS");
    }
    // The bands count the whole size held of a market.
    let held = |epic: &str| -> f64 {
        positions
            .iter()
            .filter(|position| position.epic == epic)
            .map(|position| position.size.abs())
            .sum()
    };
    let computed: Option<Vec<f64>> = stakes
        .iter()
        .map(|stake| {
            let rate = risk::rate_of(held(&stake.market), &kept.rules.get(&stake.market)?.bands)?;
            Some(stake.exposure * rate / 100.0)
        })
        .collect();
    // The total is the broker's: what Vigie computes only says how it is shared out.
    let total = account.margin.unwrap_or(0.0);
    let weights: Vec<f64> = match &computed {
        Some(margins) => margins.clone(),
        None => stakes.iter().map(|stake| stake.exposure).collect(),
    };
    let sum: f64 = weights.iter().sum();
    for (stake, weight) in stakes.iter_mut().zip(&weights) {
        stake.margin = if sum > 0.0 { total * weight / sum } else { 0.0 };
    }
    let about = computed.map(|_| (sum - total).abs() > total * MARGIN_GAP / 100.0);
    Ok((stakes, about))
}

pub(super) fn standing_name(standing: Standing) -> &'static str {
    match standing {
        Standing::Unset => "UNSET",
        Standing::Kept => "KEPT",
        Standing::Over => "OVER",
        Standing::Unsure => "UNSURE",
    }
}

fn risk_of(
    account: &LeverageAccount,
    kept: &Kept,
    capital: f64,
    stakes: &[Stake],
    about: Option<bool>,
) -> RiskView {
    let name = |index: usize| account.positions[index].name.clone();
    let year: Option<Year> = risk::year_of(&kept.closes).filter(|_| {
        stakes
            .iter()
            .all(|stake| kept.closes.contains_key(&stake.market))
    });
    let replay = year.as_ref().and_then(|year| year.replay(stakes));
    let positions = stakes
        .iter()
        .zip(&account.positions)
        .enumerate()
        .map(|(index, (stake, position))| {
            let broken = kept
                .close_out
                .and_then(|part| risk::breaking_move(stakes, capital, part, Some(&stake.market)));
            let way = match stake.side {
                Side::Buy => -1.0,
                Side::Sell => 1.0,
            };
            RiskPosition {
                deal_id: position.deal_id.clone(),
                name: position.name.clone(),
                epic: position.epic.clone(),
                side: position.side.clone(),
                share: replay
                    .as_ref()
                    .and_then(|replay| replay.shares.get(index).copied()),
                margin: about.map(|_| stake.margin),
                stop: position.stop_level,
                stop_loss: stake.stop.map(|stop| stop.loss),
                stop_days: stake
                    .stop
                    .zip(year.as_ref().and_then(|year| year.ordinary(&stake.market)))
                    .map(|(stop, ordinary)| stop.distance / ordinary),
                break_level: broken
                    .zip(position.price)
                    .map(|(percent, price)| price * (1.0 + way * percent / 100.0)),
                break_move: broken,
            }
        })
        .collect();
    let mut same_bets: Vec<(String, String)> = Vec::new();
    for (a, b) in year
        .as_ref()
        .map(|year| year.same_bets(stakes))
        .unwrap_or_default()
    {
        let pair = (name(a), name(b));
        // Several positions of a market make one pair.
        if !same_bets
            .iter()
            .any(|(x, y)| (x, y) == (&pair.0, &pair.1) || (y, x) == (&pair.0, &pair.1))
        {
            same_bets.push(pair);
        }
    }
    RiskView {
        positions,
        without_stop: stakes.iter().filter(|stake| stake.stop.is_none()).count(),
        margin_about: about == Some(true),
        same_bets,
        back: risk::way_back(stakes, capital, kept.close_out, &kept.limits).map(|back| BackView {
            reduce: back.reduce,
            close_one: back.close_one.into_iter().map(name).collect(),
            close_all: back.close_all.into_iter().map(name).collect(),
        }),
        sessions: year.as_ref().map(Year::sessions),
        worst_day: replay.map(|replay| replay.worst_day),
        chance: year
            .zip(kept.close_out)
            .and_then(|(year, part)| year.chance_of_closing(stakes, capital, part)),
    }
}

fn margin_of(account: LeverageAccount, kept: &Kept) -> MarginAccount {
    let capital = account.capital.filter(|capital| *capital > 0.0);
    let read = if account.positions.is_empty() {
        None
    } else {
        Some(stakes_of(&account, kept))
    };
    let (stakes, blocked) = match read {
        None => (None, None),
        Some(Ok(read)) => (Some(read), None),
        Some(Err(why)) => (None, Some(why)),
    };
    let limits = &kept.limits;
    let set = [
        limits.margin,
        limits.all_stops,
        limits.one_stop,
        limits.movement,
    ];
    let judged = stakes.as_ref().zip(capital).map(|((stakes, _), capital)| {
        let measures = risk::measure(stakes, capital, kept.close_out);
        (
            [
                Some(measures.margin),
                measures.all_stops,
                measures.one_stop,
                measures.movement,
            ],
            risk::judge(&measures, limits),
        )
    });
    let lines = ["MARGIN", "ALL_STOPS", "ONE_STOP", "MOVEMENT"]
        .into_iter()
        .enumerate()
        .map(|(index, kind)| LimitLine {
            kind,
            limit: set[index],
            value: judged.as_ref().and_then(|(values, _)| values[index]),
            standing: judged
                .as_ref()
                .map(|(_, standings)| standing_name(standings[index])),
        })
        .collect();
    let cushion_of =
        |capital: f64, margin: f64| kept.close_out.map(|part| capital - margin * part / 100.0);
    let figures = account.capital.zip(account.margin);
    MarginAccount {
        cushion: figures.and_then(|(capital, margin)| cushion_of(capital, margin)),
        risk: stakes
            .as_ref()
            .zip(capital)
            .map(|((stakes, about), capital)| risk_of(&account, kept, capital, stakes, *about)),
        defence: risk::TIERS
            .iter()
            .enumerate()
            .map(|(index, tier)| DefenceLine {
                tier: *tier,
                loss: figures
                    .filter(|(_, margin)| *margin > 0.0)
                    .map(|(capital, margin)| capital - margin / (tier / 100.0)),
                text: kept.defence.get(index).cloned().unwrap_or_default(),
            })
            .collect(),
        curve: kept
            .figures
            .iter()
            .filter(|(_, capital, _)| *capital > 0.0)
            .filter_map(|(t, capital, margin)| {
                Some(CushionPoint {
                    t: *t,
                    share: cushion_of(*capital, *margin)? / capital * 100.0,
                })
            })
            .collect(),
        limits: lines,
        blocked,
        close_out: kept.close_out,
        positions: account.positions.len(),
        id: account.id,
        label: account.label,
        kind: account.kind,
        currency: account.currency,
        as_of: account.as_of,
        capital: account.capital,
        margin: account.margin,
        available: account.available,
        exposure: account.exposure,
        leverage: account.leverage,
    }
}

fn paris_day(ts: i64) -> Option<NaiveDate> {
    Some(
        DateTime::from_timestamp(ts, 0)?
            .with_timezone(&Paris)
            .date_naive(),
    )
}

/// The percent of the margin where the broker of a connection starts closing.
pub(super) fn close_out_of(conn: &Connection, connection: &str) -> Result<Option<f64>, AppError> {
    Ok(connections::list(conn)?
        .into_iter()
        .find(|row| row.id == connection)
        .and_then(|row| catalogue::find(&row.broker)?.close_out)
        .map(f64::from))
}

/// What is kept of an account and of some markets.
pub(super) fn kept_of(
    conn: &Connection,
    account: &str,
    epics: &[String],
    close_out: Option<f64>,
    now: i64,
) -> Result<Kept, AppError> {
    let mut kept = Kept {
        close_out,
        limits: margin::limits_of(conn, account)?,
        figures: margin::daily_figures(conn, account, now - CURVE_DAYS * 86_400)?,
        ..Kept::default()
    };
    for tier in risk::TIERS {
        kept.defence
            .push(margin::defence_of(conn, account, tier as i64)?);
    }
    let today = paris_day(now);
    for epic in epics {
        kept.rules
            .insert(epic.clone(), margin::rules_of(conn, epic)?);
        if let Some(kind) = leverage::instrument_of(conn, epic)?.and_then(|market| market.kind) {
            kept.kinds.insert(epic.clone(), kind);
        }
        // The session of today is not over.
        let closes = leverage::candles_of(conn, epic, "1d")?
            .iter()
            .filter_map(|candle| Some((paris_day(candle.t)?, candle.c)))
            .filter(|(day, _)| Some(*day) != today)
            .collect();
        kept.closes.insert(epic.clone(), closes);
    }
    Ok(kept)
}

pub(crate) async fn margin_at(db: &Db, connection: &str, now: i64) -> Result<MarginView, AppError> {
    let view = leverage_at(db, connection).await?;
    let held: Vec<(String, Vec<String>)> = view
        .accounts
        .iter()
        .map(|account| {
            let mut epics: Vec<String> = account
                .positions
                .iter()
                .map(|position| position.epic.clone())
                .collect();
            epics.sort();
            epics.dedup();
            (account.id.clone(), epics)
        })
        .collect();
    let connection = connection.to_owned();
    let kept = db
        .call(move |conn| {
            let close_out = close_out_of(conn, &connection)?;
            held.iter()
                .map(|(account, epics)| kept_of(conn, account, epics, close_out, now))
                .collect::<Result<Vec<_>, _>>()
        })
        .await?;
    Ok(MarginView {
        accounts: view
            .accounts
            .into_iter()
            .zip(&kept)
            .map(|(account, kept)| margin_of(account, kept))
            .collect(),
    })
}

#[tauri::command]
pub async fn leverage_margin(
    state: State<'_, AppState>,
    connection: String,
) -> Result<MarginView, AppError> {
    margin_at(&state.db, &connection, Utc::now().timestamp()).await
}

/// Sets a limit of an account, in percent, or removes it.
#[tauri::command]
pub async fn leverage_limit_save(
    state: State<'_, AppState>,
    account: String,
    kind: String,
    value: Option<f64>,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| margin::set_limit(conn, &account, &kind, value))
        .await
}

/// Writes what the person will do at a tier of their plan of defence.
#[tauri::command]
pub async fn leverage_defence_save(
    state: State<'_, AppState>,
    account: String,
    tier: i64,
    text: String,
) -> Result<(), AppError> {
    if !risk::TIERS.contains(&(tier as f64)) || text.chars().count() > 200 {
        return Err(AppError::Invalid("palier ou texte impossible".into()));
    }
    state
        .db
        .call(move |conn| margin::set_defence(conn, &account, tier, &text))
        .await
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::domain::margin::Band;
    use crate::views::leverage::LeveragePosition;

    fn position(epic: &str, side: &str, price: f64, size: f64) -> LeveragePosition {
        LeveragePosition {
            deal_id: String::new(),
            name: format!("Marché fictif {epic}"),
            epic: epic.into(),
            side: side.into(),
            size,
            open_level: price,
            price: Some(price),
            gain: Some(0.0),
            exposure: Some(price * size),
            currency: "EUR".into(),
            opened_at: None,
            stop_level: None,
            limit_level: None,
            day_change: None,
            closed: false,
        }
    }

    fn account(margin: f64, positions: Vec<LeveragePosition>) -> LeverageAccount {
        LeverageAccount {
            id: "ig:A".into(),
            label: "Compte A".into(),
            kind: "CFD".into(),
            currency: "EUR".into(),
            as_of: Some(500),
            capital: Some(10_000.0),
            running_gain: Some(0.0),
            margin: Some(margin),
            available: Some(10_000.0 - margin),
            exposure: None,
            leverage: None,
            gains_agree: Some(true),
            positions,
        }
    }

    fn kept() -> Kept {
        let band = |rate| Rules {
            bands: vec![Band {
                min: 0.0,
                max: None,
                rate,
            }],
            ..Rules::default()
        };
        Kept {
            close_out: Some(50.0),
            rules: [("A".to_owned(), band(5.0)), ("B".to_owned(), band(20.0))].into(),
            ..Kept::default()
        }
    }

    fn two() -> Vec<LeveragePosition> {
        vec![
            LeveragePosition {
                stop_level: Some(98.0),
                ..position("A", "BUY", 100.0, 200.0)
            },
            position("B", "SELL", 50.0, 100.0),
        ]
    }

    #[test]
    fn the_margin_of_the_broker_is_shared_by_the_rates_and_a_gap_is_told() {
        // 20 000 at 5 % and 5 000 at 20 %: 1 000 each.
        let one = margin_of(account(2_000.0, two()), &kept());
        let risk = one.risk.unwrap();
        assert_eq!(
            (risk.positions[0].margin, risk.positions[1].margin),
            (Some(1_000.0), Some(1_000.0))
        );
        assert!(!risk.margin_about);
        assert_eq!(one.cushion, Some(9_000.0));
        // The broker holds more: its total stands, and the shares are about right.
        let more = margin_of(account(3_000.0, two()), &kept()).risk.unwrap();
        assert_eq!(more.positions[0].margin, Some(1_500.0));
        assert!(more.margin_about);
        // A rate never read: no margin per position, the rest stands.
        let unread = Kept {
            rules: HashMap::new(),
            ..kept()
        };
        let one = margin_of(account(2_000.0, two()), &unread);
        assert_eq!(one.limits[0].value, Some(20.0));
        assert_eq!(one.risk.unwrap().positions[0].margin, None);
    }

    #[test]
    fn the_stop_and_the_breaking_price_of_each_position() {
        let one = margin_of(account(2_000.0, two()), &kept()).risk.unwrap();
        assert_eq!(one.without_stop, 1);
        let (bought, sold) = (&one.positions[0], &one.positions[1]);
        assert!((bought.stop_loss.unwrap() - 400.0).abs() < 1e-6);
        assert_eq!(sold.stop_loss, None);
        // 9 000 of cushion over 20 000 of exposure: 45 % below.
        assert!((bought.break_level.unwrap() - 55.0).abs() < 1e-6);
        // The sale alone would need more than 100 %.
        assert_eq!(sold.break_level, None);
        // Without a history: neither share, chance nor ordinary days.
        assert_eq!(
            (one.sessions, one.chance, bought.stop_days),
            (None, None, None)
        );
    }

    #[test]
    fn nothing_is_calculated_on_what_is_not_sure() {
        let why = |change: fn(&mut LeverageAccount)| {
            let mut account = account(2_000.0, two());
            change(&mut account);
            let mut kept = kept();
            if account.label == "option" {
                kept.kinds
                    .insert("A".into(), "KNOCKOUTS_INDICES".to_owned());
            }
            let one = margin_of(account, &kept);
            assert!(one.risk.is_none());
            assert!(one.limits.iter().all(|line| line.standing.is_none()));
            one.blocked
        };
        assert_eq!(why(|one| one.gains_agree = Some(false)), Some("GAINS"));
        assert_eq!(why(|one| one.positions[0].price = None), Some("PRICE"));
        assert_eq!(
            why(|one| one.positions[1].currency = "USD".into()),
            Some("CURRENCY")
        );
        assert_eq!(
            why(|one| one.positions[0].stop_level = Some(101.0)),
            Some("STOP_PASSED")
        );
        assert_eq!(why(|one| one.capital = Some(-5.0)), Some("CAPITAL"));
        assert_eq!(why(|one| one.label = "option".into()), Some("OPTION"));
        // No position is not a problem.
        assert_eq!(why(|one| one.positions.clear()), None);
    }

    #[test]
    fn a_limit_exceeded_comes_with_a_way_back() {
        let mut kept = kept();
        kept.limits.margin = Some(15.0);
        let one = margin_of(account(2_000.0, two()), &kept);
        assert_eq!(one.limits[0].standing, Some("OVER"));
        assert_eq!(one.limits[1].standing, Some("UNSET"));
        let back = one.risk.unwrap().back.unwrap();
        assert_eq!(back.reduce, Some(25));
        assert_eq!(back.close_one.len(), 2);
        // The plan: what is lost before each part of the capital.
        let losses: Vec<f64> = one.defence.iter().map(|line| line.loss.unwrap()).collect();
        assert!((losses[2] - 8_000.0).abs() < 1e-6 && losses[0] < losses[1]);
    }

    pub(in crate::views) const NOW: i64 = 1_798_000_000;

    /// Four invented positions with a year of invented sessions, through the real tables.
    pub(in crate::views) async fn whole_base(balance: f64) -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(move |conn| {
            connections::ensure(conn, "ig", "IG", "IG", "DEMO", 1)?;
            conn.execute_batch(
                "INSERT INTO lev_accounts VALUES('ig:A', 'ig', 'A', 'CFD', 'Compte fictif', 'EUR');",
            )?;
            // Code, name, side, size, opened, price, stop, margin rate, common and own moves.
            type Line = (&'static str, &'static str, &'static str, f64, f64, f64, Option<f64>, f64, f64, f64);
            let lines: [Line; 4] = [
                ("A", "Indice fictif A", "BUY", 2.0, 7500.0, 7600.0, Some(7480.0), 5.0, 0.7, 0.3),
                ("B", "Devise fictive B", "SELL", 10_000.0, 1.1, 1.095, Some(1.105), 3.33, -0.1, 0.4),
                ("C", "Action fictive C", "BUY", 40.0, 120.0, 116.2, Some(115.7), 20.0, 1.3, 0.6),
                ("D", "Matière fictive D", "BUY", 50.0, 82.0, 80.0, None, 10.0, 0.2, 1.5),
            ];
            let (mut gain, mut held) = (0.0, 0.0);
            for (index, line) in lines.iter().enumerate() {
                let (epic, name, side, size, open, price, stop, rate, common, own) = *line;
                conn.execute(
                    "INSERT INTO lev_instruments VALUES(?1, ?2, 'INDICES', 'EUR', 1)",
                    [epic, name],
                )?;
                conn.execute(
                    "INSERT INTO lev_positions VALUES('ig:A', ?1, ?1, ?2, ?3, ?4, 'EUR', 1, 5, ?5, NULL)",
                    rusqlite::params![epic, side, size, open, stop],
                )?;
                conn.execute(
                    "INSERT INTO lev_prices VALUES(?1, ?2, ?2, 'TRADEABLE', ?3, 0.1)",
                    rusqlite::params![epic, price, NOW],
                )?;
                let band = Band { min: 0.0, max: None, rate };
                let rules = Rules {
                    bands: vec![band],
                    min_size: Some(0.01),
                    contract_size: Some(1.0),
                    currency: Some("EUR".into()),
                };
                margin::write_rules(conn, epic, &rules, NOW)?;
                let way = if side == "BUY" { 1.0 } else { -1.0 };
                gain += way * (price - open) * size;
                held += price * size * rate / 100.0;
                let mut close = price;
                let candles: Vec<_> = (0..400_i64)
                    .map(|day| {
                        // A noise that is always the same, one per market and one for all.
                        let noise = |seed: i64| {
                            let drawn = (day * 1_103 + seed * 7_919 + 17) * 48_271 % 65_537;
                            (drawn * drawn % 2_801) as f64 / 1_000.0 - 1.4
                        };
                        let own = own * noise(index as i64 + 1);
                        close *= 1.0 + (common * noise(0) + own) / 100.0;
                        crate::market::candles::Candle {
                            t: NOW - (400 - day) * 86_400,
                            o: close,
                            h: close,
                            l: close,
                            c: close,
                            v: 0.0,
                        }
                    })
                    .collect();
                leverage::write_candles(conn, epic, "1d", &candles, true)?;
            }
            for day in 0..30_i64 {
                leverage::add_balance(
                    conn,
                    &leverage::LevBalance {
                        account_id: "ig:A".into(),
                        as_of: NOW - day * 86_400,
                        balance: balance - ((day * 7) % 11) as f64 * 40.0,
                        deposit: held,
                        profit_loss: gain,
                        available: balance + gain - held,
                    },
                )?;
            }
            for (kind, value) in [("MARGIN", 50.0), ("ALL_STOPS", 10.0), ("ONE_STOP", 3.0), ("MOVEMENT", 10.0)] {
                margin::set_limit(conn, "ig:A", kind, Some(value))?;
            }
            margin::set_defence(conn, "ig:A", 75, "Couper la moitié de l'Indice fictif A")
        })
        .await
        .unwrap();
        db
    }

    async fn whole(balance: f64) -> MarginAccount {
        let db = whole_base(balance).await;
        margin_at(&db, "ig", NOW).await.unwrap().accounts.remove(0)
    }

    #[tokio::test]
    async fn a_whole_account_goes_from_the_tables_to_the_page() {
        let calm = whole(9_000.0).await;
        assert_eq!((calm.close_out, calm.blocked), (Some(50.0), None));
        let risk = calm.risk.unwrap();
        assert_eq!(risk.sessions, Some(250));
        let shares: f64 = risk.positions.iter().map(|one| one.share.unwrap()).sum();
        assert!((shares - 100.0).abs() < 1e-6);
        assert!(risk.positions[0].stop_days.unwrap() > 0.5);
        assert!(!risk.margin_about && risk.without_stop == 1 && risk.back.is_none());
        assert_eq!(calm.limits[1].standing, Some("UNSURE"));
        assert_eq!(calm.curve.len(), 30);
        assert_eq!(
            calm.defence[0].text,
            "Couper la moitié de l'Indice fictif A"
        );
        // The same positions over a small capital: exceeded, likelier, and a way back.
        let tight = whole(3_000.0).await;
        let tight_risk = tight.risk.unwrap();
        assert!(tight_risk.chance.unwrap() > risk.chance.unwrap());
        assert!(tight_risk.back.unwrap().reduce.is_some());
        assert_eq!(tight.limits[0].standing, Some("OVER"));
    }

    /// `VIGIE_MARGE_JSON=<file> cargo test ecrire_marge -- --ignored`: what the core answers,
    /// for `scripts/etape12.html`. Invented figures only.
    #[tokio::test]
    #[ignore = "writes the sample of the page: VIGIE_MARGE_JSON=<file>"]
    async fn ecrire_marge() {
        let path = std::env::var_os("VIGIE_MARGE_JSON").expect("VIGIE_MARGE_JSON");
        let samples = serde_json::json!({
            "calme": whole(9_000.0).await,
            "tendu": whole(3_000.0).await,
        });
        std::fs::write(path, serde_json::to_string_pretty(&samples).unwrap()).unwrap();
    }
}
