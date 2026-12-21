//! The day of a leveraged account (PLAN-9 D13): what it is worth, what it gained since the last
//! close and the curve of that gain, read from the figures stored at each synchronisation.
//!
//! The gain of the day of such an account is the change of its capital (funds plus running gains,
//! D5) since the last reading of the night before, less what the person put in or took out in
//! between. A deposit is not a gain, and a withdrawal not a loss. The exposure plays no part.
//!
//! No conversion of currency: an account that is not in euros is left out of the totals, as it is
//! left out of the value of its card.

use std::collections::BTreeSet;

use rusqlite::Connection;

use crate::db::leverage::{self, LevBalance};
use crate::error::AppError;

/// What one account says of its day.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountDay {
    pub connection_id: String,
    pub account_id: String,
    pub label: String,
    /// `CFD` or `SPREADBET`.
    pub kind: String,
    /// Capital now.
    pub total: f64,
    /// Gain of the day, deposits and withdrawals set aside.
    pub gain: f64,
    /// What the gain is compared with: the capital at the start plus what was deposited since.
    pub base: f64,
    /// Time in unix seconds and gain at that time; the last point is at `now`.
    pub curve: Vec<(i64, f64)>,
}

impl AccountDay {
    pub fn pct(&self) -> Option<f64> {
        (self.base > 1e-9).then(|| self.gain / self.base * 100.0)
    }
}

/// The figures of an account for the day, before it is placed in a connection.
#[derive(Debug, Clone, PartialEq)]
pub struct Figures {
    pub total: f64,
    pub gain: f64,
    pub base: f64,
    pub curve: Vec<(i64, f64)>,
}

/// The figures of the day from the readings of the account, oldest first, and its deposits and
/// withdrawals (time, signed amount). `None` before the first reading.
pub fn day_of(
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
        total: latest.capital(),
        gain,
        base: start.capital() + put_in,
        curve,
    })
}

/// The day of every account in euros that was read at least once.
pub fn read_days(
    conn: &Connection,
    last_night: i64,
    now: i64,
) -> Result<Vec<AccountDay>, AppError> {
    let mut found = Vec::new();
    for connection in connections(conn)? {
        for account in leverage::accounts_of(conn, &connection)? {
            if account.currency != "EUR" {
                continue;
            }
            let balances = leverage::balances_for_day(conn, &account.id, last_night)?;
            let flows: Vec<(i64, f64)> = leverage::operations_of(conn, &account.id)?
                .into_iter()
                .filter(|operation| operation.flow == "DEPOSIT" || operation.flow == "WITHDRAWAL")
                .map(|operation| (operation.ts, operation.amount))
                .collect();
            let Some(Figures {
                total,
                gain,
                base,
                curve,
            }) = day_of(&balances, &flows, last_night, now)
            else {
                continue;
            };
            found.push(AccountDay {
                connection_id: connection.clone(),
                account_id: account.id,
                label: account.label,
                kind: account.kind,
                total,
                gain,
                base,
                curve,
            });
        }
    }
    Ok(found)
}

fn connections(conn: &Connection) -> Result<Vec<String>, AppError> {
    let mut statement =
        conn.prepare("SELECT DISTINCT connection_id FROM lev_accounts ORDER BY connection_id")?;
    let rows = statement
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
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
        let Figures {
            total,
            gain,
            base,
            curve,
        } = day_of(&readings, &[], NIGHT, 1_300).unwrap();
        assert_eq!(total, 10_200.0);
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
        let Figures {
            total,
            gain,
            base,
            curve,
        } = day_of(&readings, &flows, NIGHT, 1_200).unwrap();
        assert_eq!(total, 10_730.0);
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
    fn a_capital_that_is_not_positive_has_no_percentage() {
        let day = AccountDay {
            connection_id: "ig".into(),
            account_id: "ig:A".into(),
            label: "A".into(),
            kind: "CFD".into(),
            total: 0.0,
            gain: -10.0,
            base: 0.0,
            curve: vec![],
        };
        assert_eq!(day.pct(), None);
        assert_eq!(AccountDay { base: 100.0, ..day }.pct(), Some(-10.0));
    }

    #[test]
    fn curves_are_added_by_holding_each_value_between_its_points() {
        let first = [(10, 1.0), (30, 3.0)];
        let second = [(20, 10.0), (30, 20.0)];
        let sum = add_curves(&[&first, &second]);
        assert_eq!(sum, [(10, 1.0), (20, 11.0), (30, 23.0)]);
        assert!(add_curves(&[]).is_empty());
    }

    use crate::db::leverage::{LevAccount, LevOperation};
    use crate::db::Db;

    fn stored_account(id: &str, currency: &str) -> LevAccount {
        LevAccount {
            id: format!("ig:{id}"),
            connection_id: "ig".into(),
            external_id: id.into(),
            kind: "SPREADBET".into(),
            label: format!("Compte {id}"),
            currency: currency.into(),
        }
    }

    #[tokio::test]
    async fn the_accounts_in_euros_are_read_from_the_base_and_the_others_left_out() {
        let db = Db::open_in_memory().unwrap();
        let days = db
            .call(|conn| {
                for (id, currency) in [("AAAAA", "EUR"), ("BBBBB", "USD"), ("CCCCC", "EUR")] {
                    leverage::upsert_account(conn, &stored_account(id, currency))?;
                }
                for (id, as_of, balance, gain) in [
                    ("AAAAA", 900, 10_000.0, 0.0),
                    ("AAAAA", 1_100, 11_000.0, 30.0),
                    ("BBBBB", 1_100, 500.0, 5.0),
                ] {
                    leverage::add_balance(
                        conn,
                        &LevBalance {
                            account_id: format!("ig:{id}"),
                            as_of,
                            balance,
                            deposit: 0.0,
                            profit_loss: gain,
                            available: 0.0,
                        },
                    )?;
                }
                leverage::add_operations(
                    conn,
                    &[LevOperation {
                        id: "ig:AAAAA:D1".into(),
                        account_id: "ig:AAAAA".into(),
                        ts: 1_050,
                        broker_type: "DEPO".into(),
                        flow: "DEPOSIT".into(),
                        instrument_name: None,
                        epic: None,
                        size: None,
                        open_level: None,
                        close_level: None,
                        amount: 1_000.0,
                        currency: Some("EUR".into()),
                        raw: "{}".into(),
                    }],
                )?;
                read_days(conn, NIGHT, 1_200)
            })
            .await
            .unwrap();
        // The dollar account is not converted, the one never read has no day.
        assert_eq!(days.len(), 1);
        let day = &days[0];
        assert_eq!(
            (day.account_id.as_str(), day.total, day.gain),
            ("ig:AAAAA", 11_030.0, 30.0)
        );
        assert_eq!(day.curve, [(1_100, 30.0), (1_200, 30.0)]);
    }
}
