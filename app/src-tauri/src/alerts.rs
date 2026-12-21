//! Local alerts of every kind (§ 5.4 of PLAN-4): when each triggers, when it may trigger
//! again, and what its notification says.
//!
//! An alert is judged against what has just been seen: a price, the daily candles, the gain of
//! the portfolio or the dates of the results. A day is always the day of the data, not of the
//! clock: in the morning and during a week-end, the prices still tell the move of the day before.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use crate::commands::read_entries;
use crate::db::{connections, repo, Db};
use crate::domain::earnings;
use crate::domain::indicators;
use crate::error::AppError;
use crate::market::candles::{midnight_paris, Candle, Interval};
use crate::market::BINANCE;
use crate::sync::LivePrice;
use crate::tr::models::StockDetails;
use crate::views::fiche::{series_of, STOCK_DETAILS};

/// Shown instead of the text of an alert about the user's own gains, in discreet mode.
pub const HIDDEN: &str = "Une alerte de ton portefeuille s'est déclenchée.";
const DISCREET_KEY: &str = "ui.discret";
/// A price alert waits for the price to come back this far on the other side.
const PRICE_BACK: f64 = 0.01;
/// Points by which a gain or a drop must come back under its threshold.
const GAP_BACK: f64 = 2.0;
/// Hour in Paris from which the dates of results are looked at.
const MORNING: u32 = 8;
const RSI_PERIOD: usize = 14;
const RSI_CALM: (f64, f64) = (40.0, 60.0);
const VOLUME_DAYS: usize = 20;
const YEAR_DAYS: u64 = 364;
/// Older candles say nothing of today.
const STALE_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rule {
    PriceAbove {
        price: f64,
    },
    PriceBelow {
        price: f64,
    },
    DayMove {
        pct: f64,
    },
    /// Signed: a gain when positive, a loss when negative.
    VsPru {
        pct: f64,
    },
    Drawdown {
        pct: f64,
    },
    Rsi {
        below: Option<f64>,
        above: Option<f64>,
    },
    MaCross {
        fast: usize,
        slow: usize,
    },
    High52w,
    Low52w,
    Volume {
        factor: f64,
    },
    PortfolioDay {
        pct: f64,
    },
    EarningsSoon {
        days: u32,
    },
}

impl Rule {
    /// `None` for an unknown kind or settings that make no sense.
    pub fn parse(kind: &str, params: &Value) -> Option<Rule> {
        let number = |name: &str| params.get(name).and_then(Value::as_f64);
        let positive = |name: &str| number(name).filter(|value| value.is_finite() && *value > 0.0);
        let whole = |name: &str, default: u64| match params.get(name) {
            Some(value) => value.as_u64(),
            None => Some(default),
        };
        Some(match kind {
            "PRICE_ABOVE" => Rule::PriceAbove {
                price: positive("price")?,
            },
            "PRICE_BELOW" => Rule::PriceBelow {
                price: positive("price")?,
            },
            "DAY_MOVE" => Rule::DayMove {
                pct: positive("pct")?,
            },
            "VS_PRU" => Rule::VsPru {
                pct: number("pct").filter(|pct| pct.is_finite() && *pct != 0.0)?,
            },
            "DRAWDOWN" => Rule::Drawdown {
                pct: positive("pct").filter(|pct| *pct < 100.0)?,
            },
            "RSI" => {
                let level = |name| number(name).filter(|value| (0.0..=100.0).contains(value));
                let (below, above) = (level("below"), level("above"));
                if below.is_none() && above.is_none() {
                    return None;
                }
                Rule::Rsi { below, above }
            }
            "MA_CROSS" => {
                let fast = usize::try_from(whole("fast", 50)?).ok()?;
                let slow = usize::try_from(whole("slow", 200)?).ok()?;
                if fast == 0 || fast >= slow || slow > 1000 {
                    return None;
                }
                Rule::MaCross { fast, slow }
            }
            "HIGH_52W" => Rule::High52w,
            "LOW_52W" => Rule::Low52w,
            "VOLUME" => Rule::Volume {
                factor: match params.get("factor") {
                    Some(_) => positive("factor")?,
                    None => 2.0,
                },
            },
            "PORTFOLIO_DAY" => Rule::PortfolioDay {
                pct: positive("pct")?,
            },
            "EARNINGS_SOON" => Rule::EarningsSoon {
                days: u32::try_from(whole("days", 3)?)
                    .ok()
                    .filter(|days| *days <= 60)?,
            },
            _ => return None,
        })
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Rule::PriceAbove { .. } => "PRICE_ABOVE",
            Rule::PriceBelow { .. } => "PRICE_BELOW",
            Rule::DayMove { .. } => "DAY_MOVE",
            Rule::VsPru { .. } => "VS_PRU",
            Rule::Drawdown { .. } => "DRAWDOWN",
            Rule::Rsi { .. } => "RSI",
            Rule::MaCross { .. } => "MA_CROSS",
            Rule::High52w => "HIGH_52W",
            Rule::Low52w => "LOW_52W",
            Rule::Volume { .. } => "VOLUME",
            Rule::PortfolioDay { .. } => "PORTFOLIO_DAY",
            Rule::EarningsSoon { .. } => "EARNINGS_SOON",
        }
    }

    /// The settings as they are kept, without anything the screen added.
    pub fn params(&self) -> Value {
        match *self {
            Rule::PriceAbove { price } | Rule::PriceBelow { price } => json!({ "price": price }),
            Rule::DayMove { pct }
            | Rule::VsPru { pct }
            | Rule::Drawdown { pct }
            | Rule::PortfolioDay { pct } => json!({ "pct": pct }),
            Rule::Rsi { below, above } => json!({ "below": below, "above": above }),
            Rule::MaCross { fast, slow } => json!({ "fast": fast, "slow": slow }),
            Rule::High52w | Rule::Low52w => json!({}),
            Rule::Volume { factor } => json!({ "factor": factor }),
            Rule::EarningsSoon { days } => json!({ "days": days }),
        }
    }

    /// Judged against the daily candles.
    fn reads_closes(&self) -> bool {
        matches!(
            self,
            Rule::Rsi { .. } | Rule::MaCross { .. } | Rule::Volume { .. }
        )
    }

    fn reads_year(&self) -> bool {
        matches!(self, Rule::Drawdown { .. } | Rule::High52w | Rule::Low52w)
    }

    /// Its text tells something of the user's own gains.
    fn is_personal(&self) -> bool {
        matches!(self, Rule::VsPru { .. } | Rule::PortfolioDay { .. })
    }
}

/// The year before the day of a price, in the currency of the candles.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Year {
    /// The price just received, in that currency.
    price: f64,
    /// Highest of the year, the day of the price included.
    high: f64,
    /// Highest and lowest before the day of the price.
    prior_high: f64,
    prior_low: f64,
}

/// What has just been seen.
#[derive(Debug)]
enum Seen<'a> {
    Price {
        price: f64,
        day_change: Option<f64>,
        /// Latent gain on the cost price at each broker that holds it, in percent.
        gains: Vec<(String, f64)>,
        year: Option<Year>,
        day: NaiveDate,
        /// The time kept for an alert that triggers.
        at: i64,
    },
    Closes {
        candles: &'a [Candle],
        today: NaiveDate,
    },
    Portfolio {
        pct: f64,
        day: NaiveDate,
    },
    Earnings {
        releases: &'a [NaiveDate],
        today: NaiveDate,
    },
}

struct Judgement {
    /// The alert should trigger.
    condition: bool,
    /// Clearly false again: a triggered alert that repeats may wait for the next time.
    calm: bool,
    message: String,
    /// The time kept when it is not now.
    at: Option<i64>,
}

fn paris_day(ts: i64) -> Option<NaiveDate> {
    Some(
        DateTime::from_timestamp(ts, 0)?
            .with_timezone(&Paris)
            .date_naive(),
    )
}

/// `None` when what was seen says nothing of this rule. `last` is the day it last triggered.
fn judge(rule: &Rule, seen: &Seen, last: Option<NaiveDate>) -> Option<Judgement> {
    let later = |day: NaiveDate| last.is_none_or(|last| day > last);
    let answer = |condition, calm, message| {
        Some(Judgement {
            condition,
            calm,
            message,
            at: None,
        })
    };
    match (*rule, seen) {
        (
            rule,
            Seen::Price {
                price,
                day_change,
                gains,
                year,
                day,
                at,
            },
        ) => {
            let found = match rule {
                Rule::PriceAbove { price: limit } => answer(
                    *price >= limit,
                    *price <= limit * (1.0 - PRICE_BACK),
                    format!("Le cours a dépassé {}", euros(limit)),
                ),
                Rule::PriceBelow { price: limit } => answer(
                    *price <= limit,
                    *price >= limit * (1.0 + PRICE_BACK),
                    format!("Le cours est passé sous {}", euros(limit)),
                ),
                Rule::DayMove { pct } => {
                    let change = (*day_change)?;
                    let way = if change >= 0.0 { "Hausse" } else { "Baisse" };
                    answer(
                        change.abs() >= pct,
                        later(*day),
                        format!("{way} de {} % aujourd'hui", short(change.abs())),
                    )
                }
                Rule::VsPru { pct } => {
                    // Read in the direction of the threshold: a loss grows downwards.
                    let (side, words) = if pct > 0.0 {
                        (1.0, "au-dessus de")
                    } else {
                        (-1.0, "sous")
                    };
                    // Each broker has its own cost price: one is enough, and is named when
                    // there are several.
                    let reached = gains.iter().find(|(_, gain)| gain * side >= pct.abs());
                    let place = match (gains.len(), reached) {
                        (0, _) => return None,
                        (2.., Some((broker, _))) => format!(" chez {broker}"),
                        _ => String::new(),
                    };
                    answer(
                        reached.is_some(),
                        gains
                            .iter()
                            .all(|(_, gain)| gain * side <= pct.abs() - GAP_BACK),
                        format!(
                            "Plus de {} % {words} ton prix de revient{place}",
                            short(pct.abs())
                        ),
                    )
                }
                Rule::Drawdown { pct } => {
                    let year = (*year)?;
                    let drop = (1.0 - year.price / year.high) * 100.0;
                    answer(
                        year.price <= year.high * (1.0 - pct / 100.0),
                        drop <= pct - GAP_BACK,
                        format!("{} % sous son plus haut d'un an", short(drop)),
                    )
                }
                Rule::High52w => {
                    let year = (*year)?;
                    answer(
                        year.price > year.prior_high,
                        later(*day),
                        "Nouveau plus haut sur un an".into(),
                    )
                }
                Rule::Low52w => {
                    let year = (*year)?;
                    answer(
                        year.price < year.prior_low,
                        later(*day),
                        "Nouveau plus bas sur un an".into(),
                    )
                }
                _ => None,
            };
            found.map(|judgement| Judgement {
                at: Some(*at),
                ..judgement
            })
        }
        (Rule::Rsi { below, above }, Seen::Closes { candles, today }) => {
            let closes = completed(candles, *today)?;
            let rsi = indicators::rsi(&closes, RSI_PERIOD)
                .last()
                .copied()
                .flatten()?;
            answer(
                below.is_some_and(|level| rsi < level) || above.is_some_and(|level| rsi > level),
                (RSI_CALM.0..=RSI_CALM.1).contains(&rsi),
                format!("RSI à {}", rsi.round()),
            )
        }
        (Rule::MaCross { fast, slow }, Seen::Closes { candles, today }) => {
            let closes = completed(candles, *today)?;
            let candle = candles
                .iter()
                .rfind(|candle| paris_day(candle.t).is_some_and(|day| day < *today))?;
            let day = paris_day(candle.t)?;
            let short_line = indicators::sma(&closes, fast);
            let long_line = indicators::sma(&closes, slow);
            // How far the short average is above the long one, the day before and that day.
            let gap = |back: usize| {
                let index = closes.len().checked_sub(back)?;
                Some(short_line[index]? - long_line[index]?)
            };
            let (before, now) = (gap(2)?, gap(1)?);
            let up = before <= 0.0 && now > 0.0;
            let down = before >= 0.0 && now < 0.0;
            let way = if up { "au-dessus de" } else { "sous" };
            // Each crossing is an event of its own: nothing to wait for.
            Some(Judgement {
                condition: (up || down) && later(day),
                calm: false,
                message: format!("La moyenne {fast} jours passe {way} la {slow} jours"),
                at: Some(candle.t),
            })
        }
        (Rule::Volume { factor }, Seen::Closes { candles, today }) => {
            // The volume of the day only grows: the candle of today counts.
            let (candle, before) = candles.split_last()?;
            let day = paris_day(candle.t)?;
            if (*today - day).num_days() > STALE_DAYS || before.len() < VOLUME_DAYS {
                return None;
            }
            let average = before[before.len() - VOLUME_DAYS..]
                .iter()
                .map(|candle| candle.v)
                .sum::<f64>()
                / VOLUME_DAYS as f64;
            if average <= 0.0 {
                return None;
            }
            let times = candle.v / average;
            Some(Judgement {
                condition: times >= factor,
                calm: later(day),
                message: format!("Volume {} fois supérieur à la moyenne", short(times)),
                at: Some(candle.t),
            })
        }
        (Rule::PortfolioDay { pct }, Seen::Portfolio { pct: change, day }) => {
            let sign = if *change < 0.0 { "\u{2212}" } else { "+" };
            answer(
                change.abs() >= pct,
                later(*day),
                format!(
                    "Ton portefeuille fait {sign}{} % aujourd'hui",
                    short(change.abs())
                ),
            )
        }
        (Rule::EarningsSoon { days }, Seen::Earnings { releases, today }) => {
            let next = releases.iter().find(|day| **day >= *today);
            // Waits until the publication it announced is past.
            let announced = last.and_then(|last| releases.iter().find(|day| **day >= last));
            let calm = announced.is_none_or(|day| day < today);
            let Some(next) = next else {
                return answer(false, calm, String::new());
            };
            let left = (*next - *today).num_days();
            let message = match left {
                0 => "Résultats aujourd'hui".into(),
                1 => format!("Résultats demain (le {})", short_date(*next)),
                _ => format!("Résultats dans {left} jours (le {})", short_date(*next)),
            };
            answer(left <= i64::from(days), calm, message)
        }
        _ => None,
    }
}

/// The closes of the days that are over, when the last one is recent.
fn completed(candles: &[Candle], today: NaiveDate) -> Option<Vec<f64>> {
    let over: Vec<&Candle> = candles
        .iter()
        .filter(|candle| paris_day(candle.t).is_some_and(|day| day < today))
        .collect();
    let last = paris_day(over.last()?.t)?;
    ((today - last).num_days() <= STALE_DAYS).then(|| over.iter().map(|candle| candle.c).collect())
}

/// Whether the alert triggers, and whether it is still waiting afterwards.
fn step(rule: &Rule, armed: bool, rearm: bool, judgement: &Judgement) -> (bool, bool) {
    let ready = armed || (rearm && judgement.calm);
    if !(ready && judgement.condition) {
        return (false, ready);
    }
    (true, rearm && matches!(rule, Rule::MaCross { .. }))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Triggered {
    /// `None` for the alert of the portfolio.
    pub isin: Option<String>,
    /// Title of the Windows notification.
    pub name: String,
    pub kind: &'static str,
    /// Text of the Windows notification.
    pub message: String,
}

/// Judges `rows` against what was seen, keeps what changed and returns what triggered.
fn apply(
    conn: &mut Connection,
    rows: &[(repo::AlertRow, Rule)],
    seen: &Seen,
    now: i64,
) -> Result<Vec<Triggered>, AppError> {
    let discreet = repo::setting_get(conn, DISCREET_KEY)?.as_deref() == Some("1");
    let tx = conn.transaction()?;
    let mut triggered = Vec::new();
    for (row, rule) in rows {
        let last = row.last_triggered_at.and_then(paris_day);
        let Some(judgement) = judge(rule, seen, last) else {
            continue;
        };
        let (fires, armed) = step(rule, row.armed, row.rearm, &judgement);
        if !fires {
            if armed != row.armed {
                repo::alert_set(&tx, row.id, armed, row.last_triggered_at)?;
            }
            continue;
        }
        repo::alert_set(&tx, row.id, armed, Some(judgement.at.unwrap_or(now)))?;
        repo::alert_log_insert(&tx, row.id, now, row.isin.as_deref(), &judgement.message)?;
        let name = match &row.isin {
            Some(isin) => {
                repo::instrument_get(&tx, isin)?.map_or_else(|| isin.clone(), |found| found.name)
            }
            None => "Vigie".into(),
        };
        triggered.push(Triggered {
            isin: row.isin.clone(),
            name,
            kind: rule.kind(),
            message: if discreet && rule.is_personal() {
                HIDDEN.into()
            } else {
                judgement.message
            },
        });
    }
    tx.commit()?;
    Ok(triggered)
}

/// The alerts of `isin` that may still trigger, of the rules `wanted`.
fn waiting(
    conn: &Connection,
    isin: Option<&str>,
    wanted: impl Fn(&Rule) -> bool,
) -> Result<Vec<(repo::AlertRow, Rule)>, AppError> {
    Ok(repo::alerts_of(conn, isin)?
        .into_iter()
        .filter(|row| row.armed || row.rearm)
        .filter_map(|row| {
            let params = serde_json::from_str(&row.params).ok()?;
            let rule = Rule::parse(&row.kind, &params)?;
            wanted(&rule).then_some((row, rule))
        })
        .collect())
}

/// Latent gain of the shares held, in percent of their cost, at each broker: `(its name, gain)`.
/// Two brokers have two cost prices, that the pages never add (PLAN-11 D1).
fn latent_gains(
    conn: &mut Connection,
    isin: &str,
    price: f64,
) -> Result<Vec<(String, f64)>, AppError> {
    let entries = read_entries(conn, &repo::Whose::Every)?;
    let mut held: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for entry in entries.iter().filter(|e| e.isin == isin && e.qty > 0.0) {
        let (qty, cost) = held.entry(&entry.connection_id).or_default();
        *qty += entry.qty;
        *cost += entry.cost();
    }
    let labels: HashMap<String, String> = connections::list(conn)?
        .into_iter()
        .map(|row| (row.id, row.label))
        .collect();
    Ok(held
        .into_iter()
        .filter(|(_, (_, cost))| *cost > 0.0)
        .map(|(connection, (qty, cost))| {
            let label = labels.get(connection).map_or(connection, String::as_str);
            (label.to_owned(), (price * qty / cost - 1.0) * 100.0)
        })
        .collect())
}

/// Compares a Trade Republic price, in euros, with the year of the candles on screen. When
/// they are in another currency, the move of the day is applied to their last close.
fn year_of(
    conn: &Connection,
    isin: &str,
    live: &LivePrice,
    day: NaiveDate,
) -> Result<Option<Year>, AppError> {
    let Some(series) = series_of(conn, isin)? else {
        return Ok(None);
    };
    let bounds = day
        .checked_sub_days(Days::new(YEAR_DAYS))
        .and_then(midnight_paris)
        .zip(midnight_paris(day));
    let Some((from, midnight)) = bounds else {
        return Ok(None);
    };
    let (source, symbol) = (series.source.as_str(), series.symbol.as_str());
    let unit = Interval::D1.as_str();
    let Some((prior_high, prior_low)) =
        repo::candle_extremes(conn, source, symbol, unit, from, midnight)?
    else {
        return Ok(None);
    };
    let Some((last_ts, last_close)) = repo::candle_before(conn, source, symbol, unit, midnight)?
    else {
        return Ok(None);
    };
    if midnight - last_ts > STALE_DAYS * 86_400 {
        return Ok(None);
    }
    let in_euros = match series.currency.as_deref() {
        Some(currency) => currency == "EUR",
        None => source == BINANCE,
    };
    let price = if in_euros {
        live.price
    } else if live.previous_close > 0.0 {
        last_close * live.price / live.previous_close
    } else {
        return Ok(None);
    };
    let today_high = repo::candle_extremes(conn, source, symbol, unit, midnight, i64::MAX)?
        .map_or(price, |(high, _)| high);
    Ok(Some(Year {
        price,
        high: prior_high.max(today_high).max(price),
        prior_high,
        prior_low,
    }))
}

/// The alerts of an instrument that follow its price, at each price received.
pub async fn check_price(
    db: &Db,
    isin: &str,
    live: LivePrice,
    now: i64,
) -> Result<Vec<Triggered>, AppError> {
    let isin = isin.to_owned();
    db.call(move |conn| {
        let rows = waiting(conn, Some(&isin), |rule| !rule.reads_closes())?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let today = paris_day(now);
        let Some(day) = live.day.or(today) else {
            return Ok(Vec::new());
        };
        // A price of an earlier day is dated at noon of that day.
        let at = if Some(day) == today {
            now
        } else {
            midnight_paris(day).map_or(now, |midnight| midnight + 43_200)
        };
        let gains = if rows
            .iter()
            .any(|(_, rule)| matches!(rule, Rule::VsPru { .. }))
        {
            latent_gains(conn, &isin, live.price)?
        } else {
            Vec::new()
        };
        let year = if rows.iter().any(|(_, rule)| rule.reads_year()) {
            year_of(conn, &isin, &live, day)?
        } else {
            None
        };
        let seen = Seen::Price {
            price: live.price,
            day_change: live.day_change_pct(),
            gains,
            year,
            day,
            at,
        };
        apply(conn, &rows, &seen, now)
    })
    .await
}

/// The alerts judged on the daily candles, from the cache. `updated` limits them to the
/// instruments drawn from one series, as `(source, symbol)`.
pub async fn check_closes(
    db: &Db,
    updated: Option<(String, String)>,
    today: NaiveDate,
    now: i64,
) -> Result<Vec<Triggered>, AppError> {
    db.call(move |conn| {
        let mut triggered = Vec::new();
        for isin in repo::alert_isins(conn)? {
            let rows = waiting(conn, Some(&isin), Rule::reads_closes)?;
            if rows.is_empty() {
                continue;
            }
            let Some(series) = series_of(conn, &isin)? else {
                continue;
            };
            let other = updated.as_ref().is_some_and(|(source, symbol)| {
                *source != series.source || *symbol != series.symbol
            });
            if other {
                continue;
            }
            let candles =
                repo::candles(conn, &series.source, &series.symbol, Interval::D1.as_str())?;
            let seen = Seen::Closes {
                candles: &candles,
                today,
            };
            triggered.extend(apply(conn, &rows, &seen, now)?);
        }
        Ok(triggered)
    })
    .await
}

/// The alert of the whole portfolio. `day` is the day of the latest price of what is held.
pub async fn check_portfolio(
    db: &Db,
    pct: f64,
    day: NaiveDate,
    now: i64,
) -> Result<Vec<Triggered>, AppError> {
    db.call(move |conn| {
        let rows = waiting(conn, None, |rule| matches!(rule, Rule::PortfolioDay { .. }))?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        apply(conn, &rows, &Seen::Portfolio { pct, day }, now)
    })
    .await
}

/// The instruments waiting for their results.
pub async fn earnings_isins(db: &Db) -> Result<Vec<String>, AppError> {
    db.call(|conn| {
        let mut found = Vec::new();
        for isin in repo::alert_isins(conn)? {
            let rows = waiting(conn, Some(&isin), |rule| {
                matches!(rule, Rule::EarningsSoon { .. })
            })?;
            if !rows.is_empty() {
                found.push(isin);
            }
        }
        Ok(found)
    })
    .await
}

/// The alerts about the results of an instrument, from the dates in the cache.
pub async fn check_earnings(
    db: &Db,
    isin: &str,
    today: NaiveDate,
    now: i64,
) -> Result<Vec<Triggered>, AppError> {
    let isin = isin.to_owned();
    db.call(move |conn| {
        let rows = waiting(conn, Some(&isin), |rule| {
            matches!(rule, Rule::EarningsSoon { .. })
        })?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let details: StockDetails = repo::document_get(conn, &isin, STOCK_DETAILS)?
            .and_then(|(json, _)| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let releases = earnings::release_days(&details);
        let seen = Seen::Earnings {
            releases: &releases,
            today,
        };
        apply(conn, &rows, &seen, now)
    })
    .await
}

/// The check of the morning has to be made: it is 8 or later, and it was not made today.
pub fn morning_due(hour: u32, today: NaiveDate, done: Option<NaiveDate>) -> bool {
    hour >= MORNING && done != Some(today)
}

/// Today in Paris and the time, for the checks made on a clock.
pub fn today_and_now() -> (NaiveDate, i64) {
    let now = Utc::now();
    (now.with_timezone(&Paris).date_naive(), now.timestamp())
}

/// At most one decimal, and none when it is zero: « 20 », « 5,3 ».
fn short(value: f64) -> String {
    let text = format!("{:.1}", value);
    text.strip_suffix(".0").unwrap_or(&text).replace('.', ",")
}

fn short_date(day: NaiveDate) -> String {
    const MONTHS: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    format!("{} {}", day.day(), MONTHS[day.month0() as usize])
}

/// « 1 234,50 € », as the screen writes it.
fn euros(value: f64) -> String {
    let text = format!("{:.2}", value.abs());
    let (whole, cents) = text.split_once('.').unwrap_or((&text, "00"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(digit);
    }
    let sign = if value < 0.0 { "\u{2212}" } else { "" };
    format!("{sign}{grouped},{cents}\u{a0}€")
}

#[cfg(test)]
mod tests;
