//! The gain of the day of each connection, for the tabs of the brokers (PLAN-12 D4). Each figure
//! is worked out from the accounts of its own connection; nothing is added between two of them.
//!
//! The gain of the day of a leveraged account is the change of its capital (funds plus running
//! gains) since the last reading of the night before, less what the person put in or took out in
//! between: a deposit is not a gain, and a withdrawal not a loss. The exposure plays no part.

use std::collections::BTreeSet;

use chrono::{Datelike, Days, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::commands::{gain_of_the_day, read_entries, today, DayPoint, Entry};
use crate::db::leverage::{self, LevBalance};
use crate::db::repo::Whose;
use crate::db::{connections, Db};
use crate::domain::perf;
use crate::error::AppError;
use crate::state::AppState;
use crate::sync::PriceBoard;

/// The day of one connection. Without a gain, nothing says yet how its day goes.
#[derive(Debug, Serialize)]
pub struct BrokerDay {
    /// `connections.id`.
    connection: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    gain: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pct: Option<f64>,
    /// Leveraged connections only: the pages of the others have a curve of their own.
    curve: Vec<DayPoint>,
}

/// The figures of an account for the day.
#[derive(Debug, Clone, PartialEq)]
struct Figures {
    gain: f64,
    base: f64,
    curve: Vec<(i64, f64)>,
}

/// The figures of the day from the readings of the account, oldest first, and its deposits and
/// withdrawals (time, signed amount). `None` before the first reading.
fn day_of(
    balances: &[LevBalance],
    flows: &[(i64, f64)],
    last_night: i64,
    now: i64,
) -> Option<Figures> {
    let latest = balances.last()?;
    // The last reading of the night before, else the first of the day.
    let start = balances
        .iter()
        .rev()
        .find(|reading| reading.as_of <= last_night)
        .or_else(|| balances.first())?;
    let moved = |until: i64| -> f64 {
        flows
            .iter()
            .filter(|(ts, _)| *ts > start.as_of && *ts <= until)
            .map(|(_, amount)| amount)
            .sum()
    };
    let gain_at = |reading: &LevBalance| reading.capital() - start.capital() - moved(reading.as_of);
    let mut curve: Vec<(i64, f64)> = balances
        .iter()
        .filter(|reading| reading.as_of > last_night)
        .map(|reading| (reading.as_of, gain_at(reading)))
        .collect();
    let gain = gain_at(latest);
    if now > latest.as_of {
        curve.push((now, gain));
    }
    let put_in: f64 = flows
        .iter()
        .filter(|(ts, amount)| *ts > start.as_of && *ts <= latest.as_of && *amount > 0.0)
        .map(|(_, amount)| amount)
        .sum();
    Some(Figures {
        gain,
        base: start.capital() + put_in,
        curve,
    })
}

/// The day of the leveraged accounts of a connection. `None` when one of them is not in euros
/// (Vigie does not convert here) or was not read today: a sum without it would be wrong.
fn leveraged_day(
    conn: &Connection,
    connection: &str,
    last_night: i64,
    now: i64,
) -> Result<Option<Figures>, AppError> {
    let mut days = Vec::new();
    for account in leverage::accounts_of(conn, connection)? {
        let balances = leverage::balances_for_day(conn, &account.id, last_night)?;
        let read_today = balances.last().is_some_and(|one| one.as_of > last_night);
        if account.currency != "EUR" || !read_today {
            return Ok(None);
        }
        let flows = flows_of(conn, &account.id)?;
        days.extend(day_of(&balances, &flows, last_night, now));
    }
    if days.is_empty() {
        return Ok(None);
    }
    let curves: Vec<&[(i64, f64)]> = days.iter().map(|day| day.curve.as_slice()).collect();
    Ok(Some(Figures {
        gain: days.iter().map(|day| day.gain).sum(),
        base: days.iter().map(|day| day.base).sum(),
        curve: add_curves(&curves),
    }))
}

/// Adds curves of the gain of the day. Each one holds its last value between its points, and
/// is 0 before its first: at every moment the sum is what the accounts gained together.
pub fn add_curves(curves: &[&[(i64, f64)]]) -> Vec<(i64, f64)> {
    let times: BTreeSet<i64> = curves
        .iter()
        .flat_map(|curve| curve.iter().map(|p| p.0))
        .collect();
    times
        .into_iter()
        .map(|t| {
            let sum = curves
                .iter()
                .map(|curve| {
                    curve
                        .iter()
                        .rev()
                        .find(|(at, _)| *at <= t)
                        .map_or(0.0, |(_, gain)| *gain)
                })
                .sum();
            (t, sum)
        })
        .collect()
}

pub(crate) async fn brokers_day_at(
    db: &Db,
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> Result<Vec<BrokerDay>, AppError> {
    let last_night = perf::end_of_day(today.pred_opt().unwrap_or(today));
    let (ids, entries, leveraged) = db
        .call(move |conn| {
            let ids: Vec<String> = connections::list(conn)?
                .into_iter()
                .map(|row| row.id)
                .collect();
            let mut leveraged = Vec::new();
            for id in &ids {
                leveraged.push(leveraged_day(conn, id, last_night, now)?);
            }
            Ok((ids, read_entries(conn, &Whose::Every)?, leveraged))
        })
        .await?;
    let mut mine: Vec<Vec<Entry>> = ids.iter().map(|_| Vec::new()).collect();
    for entry in entries {
        if let Some(at) = ids.iter().position(|id| *id == entry.connection_id) {
            mine[at].push(entry);
        }
    }
    Ok(ids
        .into_iter()
        .zip(mine)
        .zip(leveraged)
        .map(|((connection, entries), leveraged)| match leveraged {
            Some(day) => BrokerDay {
                connection,
                gain: Some(day.gain),
                pct: (day.base > 1e-9).then(|| day.gain / day.base * 100.0),
                curve: day
                    .curve
                    .into_iter()
                    .map(|(t, gain)| DayPoint { t, gain })
                    .collect(),
            },
            None => {
                let day = gain_of_the_day(&entries, prices, today, now);
                BrokerDay {
                    connection,
                    gain: day.map(|day| day.gain),
                    pct: day.and_then(|day| day.pct),
                    curve: Vec::new(),
                }
            }
        })
        .collect())
}

/// What an account gained over a period that begins after a given night.
#[derive(Debug, Serialize, PartialEq)]
pub struct PeriodOfAccount {
    pub gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

/// The gains of one leveraged account since the start of the week and of the month (PLAN-12
/// D17). A period that Vigie did not read from its start is absent: its figure would be the one
/// of a shorter time, under the name of a longer one.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeveragePeriods {
    pub account_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<PeriodOfAccount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<PeriodOfAccount>,
}

/// How long before the start of a period its first reading may date: a week-end and a holiday.
const START_REACH: i64 = 4 * 86_400;

fn period_of(balances: &[LevBalance], flows: &[(i64, f64)], since: i64) -> Option<PeriodOfAccount> {
    let start = balances.first()?;
    if start.as_of > since || start.as_of < since - START_REACH {
        return None;
    }
    let now = balances.last()?.as_of;
    let day = day_of(balances, flows, since, now)?;
    Some(PeriodOfAccount {
        gain: day.gain,
        pct: (day.base > 1e-9).then(|| day.gain / day.base * 100.0),
    })
}

pub(crate) async fn leverage_periods_at(
    db: &Db,
    connection: &str,
    today: NaiveDate,
) -> Result<Vec<LeveragePeriods>, AppError> {
    let monday = today
        .checked_sub_days(Days::new(today.weekday().num_days_from_monday().into()))
        .unwrap_or(today);
    let first = today.with_day(1).unwrap_or(today);
    let night_before = |day: NaiveDate| perf::end_of_day(day.pred_opt().unwrap_or(day));
    let (week, month) = (night_before(monday), night_before(first));
    let connection = connection.to_owned();
    db.call(move |conn| {
        let mut found = Vec::new();
        for account in leverage::accounts_of(conn, &connection)? {
            let flows = flows_of(conn, &account.id)?;
            let since = |night| -> Result<_, AppError> {
                let balances = leverage::balances_for_day(conn, &account.id, night)?;
                Ok(period_of(&balances, &flows, night))
            };
            found.push(LeveragePeriods {
                week: since(week)?,
                month: since(month)?,
                account_id: account.id.clone(),
            });
        }
        Ok(found)
    })
    .await
}

/// The deposits and withdrawals of an account, with their time.
fn flows_of(conn: &Connection, account: &str) -> Result<Vec<(i64, f64)>, AppError> {
    Ok(leverage::operations_of(conn, account)?
        .into_iter()
        .filter(|operation| operation.flow == "DEPOSIT" || operation.flow == "WITHDRAWAL")
        .map(|operation| (operation.ts, operation.amount))
        .collect())
}

#[tauri::command]
pub async fn leverage_periods(
    state: State<'_, AppState>,
    connection: String,
) -> Result<Vec<LeveragePeriods>, AppError> {
    leverage_periods_at(&state.db, &connection, today()).await
}

#[tauri::command]
pub async fn brokers_day(state: State<'_, AppState>) -> Result<Vec<BrokerDay>, AppError> {
    brokers_day_at(&state.db, &state.prices, today(), Utc::now().timestamp()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: i64 = 1_000;

    fn reading(as_of: i64, balance: f64, profit_loss: f64) -> LevBalance {
        LevBalance {
            account_id: "ig:AAAAA".into(),
            as_of,
            balance,
            deposit: 0.0,
            profit_loss,
            available: 0.0,
        }
    }

    #[test]
    fn the_gain_of_the_day_is_the_change_of_the_capital_since_the_night_before() {
        let readings = [
            reading(900, 10_000.0, 100.0),
            reading(1_100, 10_000.0, 150.0),
            reading(1_200, 10_080.0, 120.0),
        ];
        let Figures { gain, base, curve } = day_of(&readings, &[], NIGHT, 1_300).unwrap();
        assert_eq!(gain, 100.0);
        assert_eq!(base, 10_100.0);
        // Two readings today, then the point of now, which is the figure.
        assert_eq!(curve, [(1_100, 50.0), (1_200, 100.0), (1_300, 100.0)]);
    }

    #[test]
    fn a_deposit_is_not_a_gain_and_a_withdrawal_not_a_loss() {
        let readings = [
            reading(900, 10_000.0, 0.0),
            reading(1_100, 11_000.0, 30.0),
            reading(1_200, 10_700.0, 30.0),
        ];
        let flows = [(1_050, 1_000.0), (1_150, -300.0)];
        let Figures { gain, base, curve } = day_of(&readings, &flows, NIGHT, 1_200).unwrap();
        // 10 730 - 10 000 - 1 000 + 300
        assert_eq!(gain, 30.0);
        // Compared with the capital at the start plus what was put in; the withdrawal does not
        // shrink it.
        assert_eq!(base, 11_000.0);
        assert_eq!(curve, [(1_100, 30.0), (1_200, 30.0)]);
        // A flow of the night before the start is already in the figures of the start.
        let gain = day_of(&readings, &[(800, 5_000.0)], NIGHT, 1_200)
            .unwrap()
            .gain;
        assert_eq!(gain, 730.0);
    }

    #[test]
    fn with_nothing_read_before_today_the_first_reading_is_the_start() {
        let readings = [
            reading(1_100, 10_000.0, 40.0),
            reading(1_200, 10_000.0, 90.0),
        ];
        let Figures { gain, curve, .. } = day_of(&readings, &[], NIGHT, 1_200).unwrap();
        assert_eq!(gain, 50.0);
        assert_eq!(curve, [(1_100, 0.0), (1_200, 50.0)]);
    }

    #[test]
    fn nothing_read_gives_no_day() {
        assert!(day_of(&[], &[], NIGHT, 1_200).is_none());
    }

    #[test]
    fn curves_are_added_by_holding_each_value_between_its_points() {
        let sum = add_curves(&[&[(10, 1.0), (30, 3.0)], &[(20, 10.0), (30, 20.0)]]);
        assert_eq!(sum, [(10, 1.0), (20, 11.0), (30, 23.0)]);
        assert!(add_curves(&[]).is_empty());
    }
    #[test]
    fn a_period_needs_a_reading_from_its_start_and_leaves_the_deposits_out() {
        let reading = |as_of, balance| LevBalance {
            account_id: "ig:A".into(),
            as_of,
            balance,
            deposit: 0.0,
            profit_loss: 0.0,
            available: balance,
        };
        let since = 1_000_000;
        let read = [reading(since - 100, 1000.0), reading(since + 500, 1600.0)];
        let period = period_of(&read, &[(since + 100, 500.0)], since).unwrap();
        assert_eq!(period.gain, 100.0);
        assert!((period.pct.unwrap() - 100.0 / 1500.0 * 100.0).abs() < 1e-9);
        // Read only since the middle of the period, or not for weeks before it: no figure.
        assert_eq!(period_of(&read[1..], &[], since), None);
        let old = [
            reading(since - START_REACH - 1, 1000.0),
            reading(since + 500, 1600.0),
        ];
        assert_eq!(period_of(&old, &[], since), None);
    }
}
