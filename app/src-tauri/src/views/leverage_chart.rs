//! The chart of a market of a leveraged broker (PLAN-12 D11): its candles, read at the broker
//! and kept, and the indicators computed on them.
//!
//! The broker counts the points of history it gives in a quota of the week: only the series on
//! screen is read, only what is missing since its last read, and the last candle follows the
//! price that the synchronisation reads every minute.

use std::sync::Arc;

use chrono::Utc;
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::broker::catalogue::IG_CONNECTION;
use crate::broker::ig::Ig;
use crate::commands::{bars_of, compute, ChartData, IndicatorSpec};
use crate::db::leverage::{self, LevPrice};
use crate::db::repo;
use crate::db::Db;
use crate::error::{AppError, ErrorLog};
use crate::events;
use crate::ig::{IgClient, HISTORY_SPENT, SOURCE};
use crate::market::candles::Candle;
use crate::state::AppState;

/// Before the key of a market, where the screens and the drawings name it.
const PREFIX: &str = "IG:";
/// The setting that says when a series was last read, followed by its unit and its market.
const READ: &str = "lev.candles.read.";
/// The setting that says until when IG is not asked for history, its quota being spent.
const BLOCKED: &str = "lev.candles.blocked";
const BLOCKED_FOR: i64 = 3600;
/// A market that is not traded is not asked again before this long.
const CLOSED_EVERY: i64 = 3600;

/// How a unit of the chart is read at IG.
struct Unit {
    /// IG's name of the resolution.
    resolution: &'static str,
    /// Seconds a candle lasts.
    step: i64,
    /// How old the last read must be for another.
    every: i64,
    /// The candles of the first read.
    first: u32,
}

fn unit_of(unit: &str) -> Option<Unit> {
    let (resolution, step, every, first) = match unit {
        "1m" => ("MINUTE", 60, 55, 300),
        "5m" => ("MINUTE_5", 300, 295, 300),
        "15m" => ("MINUTE_15", 900, 895, 300),
        "1h" => ("HOUR", 3600, 3595, 300),
        "1d" => ("DAY", 86_400, 6 * 3600, 400),
        "1w" => ("WEEK", 7 * 86_400, 86_400, 200),
        "1mo" => ("MONTH", 30 * 86_400, 86_400, 120),
        _ => return None,
    };
    Some(Unit {
        resolution,
        step,
        every,
        first,
    })
}

/// How many candles to ask now, and whether they replace the series; `None` when what is kept
/// is good enough.
fn wanted(unit: &Unit, read: Option<i64>, now: i64, closed: bool) -> Option<(u32, bool)> {
    let Some(read) = read else {
        return Some((unit.first, true));
    };
    let age = now - read;
    if age < unit.every || (closed && age < CLOSED_EVERY) {
        return None;
    }
    // The one that was forming at the last read, and the ones since.
    let missing = u32::try_from(age / unit.step + 2).unwrap_or(u32::MAX);
    Some(if missing >= unit.first {
        // Too long ago to join up with what is kept.
        (unit.first, true)
    } else {
        (missing, false)
    })
}

/// The last candle carried to the price read after it, while it is still the same one. The
/// price is the middle of the two, as the candles are.
fn follow(candles: &mut [Candle], unit: &str, step: i64, price: &LevPrice, read: i64) {
    let (Some(last), Some(bid), Some(offer)) = (candles.last_mut(), price.bid, price.offer) else {
        return;
    };
    let day = |ts: i64| {
        chrono::DateTime::from_timestamp(ts, 0).map(|t| t.with_timezone(&Paris).date_naive())
    };
    let same = if unit == "1d" {
        day(last.t) == day(price.as_of)
    } else {
        price.as_of >= last.t && price.as_of < last.t + step
    };
    if price.as_of <= read || !same || price.status.as_deref() != Some("TRADEABLE") {
        return;
    }
    let middle = (bid + offer) / 2.0;
    last.c = middle;
    last.h = last.h.max(middle);
    last.l = last.l.min(middle);
}

#[derive(Serialize)]
pub struct LeverageChart {
    #[serde(flatten)]
    chart: ChartData,
    /// What keeps the candles from being complete, for the line under the chart.
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// One read of one series at IG, stored. `run` writes the failure in the journal.
struct Reading {
    db: Db,
    errors: ErrorLog,
    client: Arc<IgClient>,
    epic: String,
    unit: String,
}

impl Reading {
    async fn run(&self, resolution: &str, points: u32, whole: bool) -> Result<(), AppError> {
        let now = Utc::now().timestamp();
        let read = self.read(resolution, points, whole, now).await;
        if let Err(error) = &read {
            self.errors
                .record_error(SOURCE, "prices-history", &error.to_string())
                .await;
        }
        read
    }

    async fn read(
        &self,
        resolution: &str,
        points: u32,
        whole: bool,
        now: i64,
    ) -> Result<(), AppError> {
        let read = Ig {
            client: &self.client,
        }
        .candles(&self.epic, resolution, points)
        .await;
        match read {
            Ok(candles) => {
                let (epic, unit) = (self.epic.clone(), self.unit.clone());
                self.db
                    .call(move |conn| {
                        let tx = conn.unchecked_transaction()?;
                        leverage::write_candles(&tx, &epic, &unit, &candles, whole)?;
                        repo::setting_set(&tx, &format!("{READ}{unit}.{epic}"), &now.to_string())?;
                        tx.commit()?;
                        Ok(())
                    })
                    .await
            }
            Err(error) => {
                if matches!(&error, AppError::Market { message, .. } if message == HISTORY_SPENT) {
                    let until = (now + BLOCKED_FOR).to_string();
                    self.db
                        .call(move |conn| repo::setting_set(conn, BLOCKED, &until))
                        .await?;
                }
                Err(error)
            }
        }
    }
}

/// What is kept of a series, and what says whether to read it again.
struct Kept {
    candles: Vec<Candle>,
    read: Option<i64>,
    blocked: bool,
    price: Option<LevPrice>,
    currency: Option<String>,
}

async fn kept(db: &Db, epic: &str, unit: &str, now: i64) -> Result<Kept, AppError> {
    let (epic, unit) = (epic.to_owned(), unit.to_owned());
    db.call(move |conn| {
        // Only a market Vigie holds is ever asked: its code goes in the address.
        let market = leverage::instrument_of(conn, &epic)?
            .ok_or_else(|| AppError::Invalid(format!("marché IG inconnu : {epic}")))?;
        let number = |text: Option<String>| text.and_then(|text| text.parse::<i64>().ok());
        Ok(Kept {
            candles: leverage::candles_of(conn, &epic, &unit)?,
            read: number(repo::setting_get(conn, &format!("{READ}{unit}.{epic}"))?),
            blocked: number(repo::setting_get(conn, BLOCKED)?).is_some_and(|until| now < until),
            price: leverage::price_of(conn, &epic)?,
            currency: market.currency,
        })
    })
    .await
}

/// Completes the daily candles of the markets held, for the year the margin page replays
/// (PLAN-17 D21): the same series as the daily chart, so that nothing is paid twice. Stops at
/// the first failure; what is kept stays.
pub(crate) async fn keep_daily(
    db: &Db,
    errors: &ErrorLog,
    client: &Arc<IgClient>,
    epics: &[String],
    now: i64,
) -> Result<(), AppError> {
    const DAY: &str = "1d";
    let Some(unit) = unit_of(DAY) else {
        return Ok(());
    };
    for epic in epics {
        let series = kept(db, epic, DAY, now).await?;
        if series.blocked {
            return Ok(());
        }
        let closed = series
            .price
            .and_then(|price| price.status)
            .is_some_and(|status| status != "TRADEABLE");
        if let Some((points, whole)) = wanted(&unit, series.read, now, closed) {
            Reading {
                db: db.clone(),
                errors: errors.clone(),
                client: Arc::clone(client),
                epic: epic.clone(),
                unit: DAY.to_owned(),
            }
            .read(unit.resolution, points, whole, now)
            .await?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn leverage_chart_data(
    app: AppHandle,
    state: State<'_, AppState>,
    connection: String,
    epic: String,
    unit: String,
    indicators: Vec<IndicatorSpec>,
) -> Result<LeverageChart, AppError> {
    if connection != IG_CONNECTION {
        return Err(AppError::Invalid(format!(
            "connexion inconnue : {connection}"
        )));
    }
    let asked = unit_of(&unit).ok_or_else(|| AppError::Invalid(format!("unknown unit: {unit}")))?;
    let now = Utc::now().timestamp();
    let mut series = kept(&state.db, &epic, &unit, now).await?;
    let closed = series
        .price
        .as_ref()
        .and_then(|price| price.status.as_deref())
        .is_some_and(|status| status != "TRADEABLE");

    let mut load_failed = false;
    let due = wanted(&asked, series.read, now, closed).filter(|_| !series.blocked);
    let client = state.ig.client();
    let offline = client.is_none();
    if let (Some((points, whole)), Some(client)) = (due, client) {
        let name = format!("{unit}.{epic}");
        if state.ig.begin_candles(&name) {
            let reading = Reading {
                db: state.db.clone(),
                errors: state.errors.clone(),
                client,
                epic: epic.clone(),
                unit: unit.clone(),
            };
            let link = Arc::clone(&state.ig);
            if series.candles.is_empty() {
                let read = reading.run(asked.resolution, points, whole).await;
                link.end_candles(&name);
                load_failed = read.is_err();
                series = kept(&state.db, &epic, &unit, now).await?;
            } else {
                // What is kept shows at once; the screen asks again once the rest is there.
                let resolution = asked.resolution;
                let (market, unit) = (epic.clone(), unit.clone());
                tauri::async_runtime::spawn(async move {
                    let read = reading.run(resolution, points, whole).await;
                    link.end_candles(&name);
                    if read.is_ok() {
                        events::candles_updated(&app, format!("{PREFIX}{market}"), unit);
                    }
                });
            }
        }
    }

    let mut candles = series.candles;
    if let (Some(price), Some(read)) = (&series.price, series.read) {
        follow(&mut candles, &unit, asked.step, price, read);
    }
    let note = if series.blocked {
        Some(HISTORY_SPENT.to_owned())
    } else if offline {
        Some("IG n'est pas connecté : ces bougies sont celles de la dernière lecture.".to_owned())
    } else {
        None
    };
    let bars = bars_of(&candles);
    let indicators = indicators
        .iter()
        .map(|spec| compute(spec, &bars))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LeverageChart {
        chart: ChartData {
            candles,
            indicators,
            trades: Vec::new(),
            pru: None,
            pru_converted: false,
            currency: series.currency,
            load_failed,
        },
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(as_of: i64, status: &str) -> LevPrice {
        LevPrice {
            epic: "E".into(),
            bid: Some(109.0),
            offer: Some(111.0),
            status: Some(status.into()),
            as_of,
            day_change: None,
        }
    }

    fn candle(t: i64) -> Candle {
        Candle {
            t,
            o: 100.0,
            h: 105.0,
            l: 95.0,
            c: 101.0,
            v: 1.0,
        }
    }

    #[test]
    fn a_series_is_read_whole_once_then_only_what_is_missing() {
        let minute = unit_of("1m").unwrap();
        assert_eq!(wanted(&minute, None, 10_000, false), Some((300, true)));
        // Read less than a minute ago.
        assert_eq!(wanted(&minute, Some(9_970), 10_000, false), None);
        assert_eq!(
            wanted(&minute, Some(9_880), 10_000, false),
            Some((4, false))
        );
        // A closed market is left alone for an hour.
        assert_eq!(wanted(&minute, Some(9_000), 10_000, true), None);
        // Too long ago to join up: read again, and replaced.
        assert_eq!(wanted(&minute, Some(0), 100_000, false), Some((300, true)));
        let day = unit_of("1d").unwrap();
        assert_eq!(wanted(&day, Some(0), 3600, false), None);
        assert_eq!(wanted(&day, Some(0), 3 * 86_400, false), Some((5, false)));
    }

    #[test]
    fn the_last_candle_follows_the_price_only_while_it_forms() {
        let read = 1_000;
        let mut candles = vec![candle(960)];
        follow(&mut candles, "5m", 300, &price(1_100, "TRADEABLE"), read);
        assert_eq!(
            (candles[0].c, candles[0].h, candles[0].l),
            (110.0, 110.0, 95.0)
        );
        // A price of the next candle, a closed market, or an older price change nothing.
        for unchanged in [
            price(1_300, "TRADEABLE"),
            price(1_100, "EDITS_ONLY"),
            price(900, "TRADEABLE"),
        ] {
            let mut candles = vec![candle(960)];
            follow(&mut candles, "5m", 300, &unchanged, read);
            assert_eq!(candles[0].c, 101.0);
        }
    }
}
