//! The review of the closed positions of a leveraged connection (PLAN-12, D15), from the
//! operations Vigie keeps: per account, never added across accounts, since their currencies may
//! differ. The result of the closed positions is the sum of what the broker says of each; the
//! fees and adjustments are told apart, and so are the deposits and withdrawals.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDateTime};
use serde::Serialize;
use tauri::State;

use crate::broker::ig::{category_of, option_of, Category};
use crate::db::leverage::{self, LevAccount, LevOperation};
use crate::db::Db;
use crate::domain::bilan::paris_day;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClosedPosition {
    pub id: String,
    pub name: String,
    /// `BUY` or `SELL`; absent when neither the levels nor the size tell it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<i64>,
    pub closed_at: i64,
    /// `2026-12`, the month of the close in Paris.
    pub month: String,
    pub gain: f64,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sums {
    /// The result of the closed positions.
    pub gain: f64,
    pub trades: usize,
    pub wins: usize,
    pub losses: usize,
    /// The premiums of the barrier options: those received less those paid.
    pub options: f64,
    /// Financing, interests, commissions, taxes and corrections, with their sign.
    pub fees: f64,
    pub dividends: f64,
    pub deposits: f64,
    /// Negative: what left IG.
    pub withdrawals: f64,
    /// Moved from the other accounts, less what was moved to them.
    pub transfers: f64,
}

/// The premiums of one barrier option.
#[derive(Debug, Serialize, PartialEq)]
pub struct OptionLine {
    pub name: String,
    /// Positive.
    pub paid: f64,
    pub received: f64,
    /// The last premium.
    pub ts: i64,
}

/// A line that is neither a position nor a premium.
#[derive(Debug, Serialize, PartialEq)]
pub struct Movement {
    pub ts: i64,
    pub label: String,
    /// `FEE`, `DIVIDEND`, `CASH` or `TRANSFER`.
    pub kind: &'static str,
    pub amount: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Month {
    pub month: String,
    #[serde(flatten)]
    pub sums: Sums,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Market {
    pub name: String,
    pub gain: f64,
    pub trades: usize,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryAccount {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub currency: String,
    /// The first operation kept: the review starts there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    pub totals: Sums,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average_win: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average_loss: Option<f64>,
    /// The latest month first.
    pub months: Vec<Month>,
    /// The best market first.
    pub markets: Vec<Market>,
    /// The latest close first.
    pub closed: Vec<ClosedPosition>,
    /// The latest premium first.
    pub options: Vec<OptionLine>,
    /// The latest first.
    pub movements: Vec<Movement>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct LeverageHistory {
    pub accounts: Vec<HistoryAccount>,
}

/// The sense of a closed position. A gain on a rising level is a purchase, a gain on a falling
/// one a sale: the levels and the result say it surely. A flat one leaves it to the sign of the
/// size.
fn side_of(operation: &LevOperation) -> Option<&'static str> {
    let moved = operation
        .close_level
        .zip(operation.open_level)
        .map(|(close, open)| (close - open) * operation.amount)
        .filter(|product| *product != 0.0);
    let sign = moved.or(operation.size.filter(|size| *size != 0.0))?;
    Some(if sign > 0.0 { "BUY" } else { "SELL" })
}

/// When the position was opened, from what IG said of the operation (UTC).
fn opened_at(raw: &str) -> Option<i64> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let text = value.get("openDateUtc")?.as_str()?;
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|time| time.and_utc().timestamp())
}

fn month_of(ts: i64) -> String {
    paris_day(ts).map_or_else(String::new, |day| {
        format!("{:04}-{:02}", day.year(), day.month())
    })
}

fn category(operation: &LevOperation) -> Category {
    let name = operation.instrument_name.as_deref().unwrap_or_default();
    // A type never seen is money that moved without being a position: with the fees.
    category_of(&operation.broker_type, name).unwrap_or(Category::Fee)
}

fn add(sums: &mut Sums, operation: &LevOperation) {
    let amount = operation.amount;
    match category(operation) {
        Category::Closed => {
            sums.gain += amount;
            sums.trades += 1;
            sums.wins += usize::from(amount > 0.0);
            sums.losses += usize::from(amount < 0.0);
        }
        Category::Premium => sums.options += amount,
        Category::Fee => sums.fees += amount,
        Category::Dividend => sums.dividends += amount,
        Category::Cash if amount < 0.0 => sums.withdrawals += amount,
        Category::Cash => sums.deposits += amount,
        Category::Transfer => sums.transfers += amount,
    }
}

fn history_of(
    account: LevAccount,
    as_of: Option<i64>,
    operations: &[LevOperation],
) -> HistoryAccount {
    let mut totals = Sums::default();
    let mut months: BTreeMap<String, Sums> = BTreeMap::new();
    let mut markets: BTreeMap<String, (f64, usize)> = BTreeMap::new();
    let mut closed = Vec::new();
    let mut options: BTreeMap<String, OptionLine> = BTreeMap::new();
    let mut movements = Vec::new();
    let (mut won, mut lost) = (0.0, 0.0);
    for operation in operations {
        let month = month_of(operation.ts);
        add(&mut totals, operation);
        add(months.entry(month.clone()).or_default(), operation);
        let kind = match category(operation) {
            Category::Closed => None,
            Category::Premium => {
                let full = operation.instrument_name.as_deref().unwrap_or_default();
                let name = option_of(full).to_owned();
                let line = options.entry(name.clone()).or_insert(OptionLine {
                    name,
                    paid: 0.0,
                    received: 0.0,
                    ts: operation.ts,
                });
                if operation.amount < 0.0 {
                    line.paid -= operation.amount;
                } else {
                    line.received += operation.amount;
                }
                line.ts = line.ts.max(operation.ts);
                continue;
            }
            Category::Fee => Some("FEE"),
            Category::Dividend => Some("DIVIDEND"),
            Category::Cash => Some("CASH"),
            Category::Transfer => Some("TRANSFER"),
        };
        if let Some(kind) = kind {
            movements.push(Movement {
                ts: operation.ts,
                label: operation.instrument_name.clone().unwrap_or_default(),
                kind,
                amount: operation.amount,
            });
            continue;
        }
        let name = operation
            .instrument_name
            .clone()
            .unwrap_or_else(|| "Marché sans nom".to_owned());
        let market = markets.entry(name.clone()).or_default();
        market.0 += operation.amount;
        market.1 += 1;
        if operation.amount > 0.0 {
            won += operation.amount;
        } else {
            lost += operation.amount;
        }
        closed.push(ClosedPosition {
            id: operation.id.clone(),
            name,
            side: side_of(operation),
            size: operation.size.map(f64::abs),
            open_level: operation.open_level,
            close_level: operation.close_level,
            opened_at: opened_at(&operation.raw),
            closed_at: operation.ts,
            month,
            gain: operation.amount,
        });
    }
    closed.sort_by(|a, b| b.closed_at.cmp(&a.closed_at).then(a.id.cmp(&b.id)));
    movements.sort_by_key(|movement| std::cmp::Reverse(movement.ts));
    let mut options: Vec<OptionLine> = options.into_values().collect();
    options.sort_by_key(|option| std::cmp::Reverse(option.ts));
    let mut markets: Vec<Market> = markets
        .into_iter()
        .map(|(name, (gain, trades))| Market { name, gain, trades })
        .collect();
    markets.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    HistoryAccount {
        since: operations.iter().map(|operation| operation.ts).min(),
        as_of,
        average_win: (totals.wins > 0).then(|| won / totals.wins as f64),
        average_loss: (totals.losses > 0).then(|| lost / totals.losses as f64),
        months: months
            .into_iter()
            .rev()
            .map(|(month, sums)| Month { month, sums })
            .collect(),
        markets,
        closed,
        options,
        movements,
        totals,
        id: account.id,
        label: account.label,
        kind: account.kind,
        currency: account.currency,
    }
}

/// The review of every account of a connection, from what was kept.
pub(crate) async fn history_at(db: &Db, connection: &str) -> Result<LeverageHistory, AppError> {
    let connection = connection.to_owned();
    db.call(move |conn| {
        let mut accounts = Vec::new();
        for account in leverage::accounts_of(conn, &connection)? {
            let as_of = leverage::latest_balance(conn, &account.id)?.map(|balance| balance.as_of);
            let operations = leverage::operations_of(conn, &account.id)?;
            accounts.push(history_of(account, as_of, &operations));
        }
        Ok(LeverageHistory { accounts })
    })
    .await
}

#[tauri::command]
pub async fn leverage_history(
    state: State<'_, AppState>,
    connection: String,
) -> Result<LeverageHistory, AppError> {
    history_at(&state.db, &connection).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-09 14:02:11 UTC.
    const DECEMBER: i64 = 1_796_824_931;
    /// 2026-11-30 23:30:00 UTC, already December in Paris.
    const NIGHT: i64 = 1_796_081_400;
    const NOVEMBER: i64 = NIGHT - 86_400;

    fn account() -> LevAccount {
        LevAccount {
            id: "ig:AAAAA".into(),
            connection_id: "ig".into(),
            external_id: "AAAAA".into(),
            kind: "CFD".into(),
            label: "Compte fictif".into(),
            currency: "EUR".into(),
        }
    }

    fn operation(id: &str, ts: i64, kind: &str, flow: &str, amount: f64) -> LevOperation {
        LevOperation {
            id: id.into(),
            account_id: "ig:AAAAA".into(),
            ts,
            broker_type: kind.into(),
            flow: flow.into(),
            instrument_name: Some("Marché fictif A".into()),
            epic: None,
            size: None,
            open_level: None,
            close_level: None,
            amount,
            currency: Some("EUR".into()),
            raw: "{}".into(),
        }
    }

    fn named(id: &str, ts: i64, kind: &str, name: &str, amount: f64) -> LevOperation {
        let mut line = operation(id, ts, kind, "OTHER", amount);
        line.instrument_name = Some(name.into());
        line
    }

    fn deal(id: &str, ts: i64, amount: f64) -> LevOperation {
        operation(id, ts, "DEAL", "NONE", amount)
    }

    #[test]
    fn the_result_is_the_closed_positions_and_the_rest_is_told_apart() {
        let read = history_of(
            account(),
            Some(5),
            &[
                named("d", NOVEMBER, "DEPO", "Paiement par carte", 1000.0),
                deal("a", NOVEMBER, -40.0),
                deal("b", DECEMBER, 125.5),
                deal("c", DECEMBER, 0.0),
                operation("f", DECEMBER, "WITH", "WITHDRAWAL", -1.5),
                named("p", DECEMBER, "WITH", "Prime option payée Fictif", -30.0),
                named(
                    "q",
                    DECEMBER,
                    "DEPO",
                    "Option premium received Fictif",
                    50.0,
                ),
                named("w", DECEMBER, "WITH", "Paypal withdrawal", -200.0),
            ],
        );
        assert_eq!(
            read.totals,
            Sums {
                gain: 85.5,
                trades: 3,
                wins: 1,
                losses: 1,
                options: 20.0,
                fees: -1.5,
                dividends: 0.0,
                deposits: 1000.0,
                withdrawals: -200.0,
                transfers: 0.0,
            }
        );
        assert_eq!(
            (read.average_win, read.average_loss),
            (Some(125.5), Some(-40.0))
        );
        assert_eq!(read.since, Some(NOVEMBER));
        let months: Vec<_> = read
            .months
            .iter()
            .map(|m| (&*m.month, m.sums.gain))
            .collect();
        assert_eq!(months, [("2026-12", 125.5), ("2026-11", -40.0)]);
        assert_eq!(read.closed.len(), 3);
        assert_eq!(read.closed[2].id, "a");
        assert_eq!(read.movements.len(), 3);
        let option = &read.options[0];
        assert_eq!(
            (&*option.name, option.paid, option.received),
            ("Fictif", 30.0, 50.0)
        );
    }

    #[test]
    fn a_month_is_the_one_of_paris() {
        assert_eq!(month_of(NIGHT), "2026-12");
    }

    #[test]
    fn the_sense_comes_from_the_levels_and_the_result() {
        let mut sold = deal("s", DECEMBER, 8.0);
        (sold.open_level, sold.close_level, sold.size) = (Some(50.0), Some(49.0), Some(8.0));
        assert_eq!(side_of(&sold), Some("SELL"));
        sold.amount = -8.0;
        assert_eq!(side_of(&sold), Some("BUY"));
        // A flat one: the sign of the size, or nothing.
        sold.close_level = sold.open_level;
        sold.size = Some(-3.0);
        assert_eq!(side_of(&sold), Some("SELL"));
        sold.size = None;
        assert_eq!(side_of(&sold), None);
    }

    #[test]
    fn the_opening_is_read_from_what_ig_said() {
        assert_eq!(
            opened_at(r#"{"openDateUtc":"2026-12-09T14:02:11"}"#),
            Some(DECEMBER)
        );
        assert_eq!(opened_at("{}"), None);
    }

    #[test]
    fn markets_are_summed_the_best_first() {
        let mut other = deal("z", DECEMBER, -10.0);
        other.instrument_name = Some("Marché fictif B".into());
        let read = history_of(
            account(),
            None,
            &[other, deal("a", DECEMBER, 5.0), deal("b", DECEMBER, 7.0)],
        );
        let markets: Vec<_> = read
            .markets
            .iter()
            .map(|m| (&*m.name, m.gain, m.trades))
            .collect();
        assert_eq!(
            markets,
            [("Marché fictif A", 12.0, 2), ("Marché fictif B", -10.0, 1)]
        );
    }

    #[tokio::test]
    async fn each_account_of_the_connection_has_its_own_review() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment, created_at)
                 VALUES('ig', 'IG', 'IG', 'DEMO', 1)",
                [],
            )?;
            for external in ["AAAAA", "BBBBB"] {
                let mut one = account();
                one.id = format!("ig:{external}");
                one.external_id = external.into();
                leverage::upsert_account(conn, &one)?;
            }
            leverage::add_operations(conn, &[deal("ig:AAAAA:1", DECEMBER, 3.0)])?;
            Ok(())
        })
        .await
        .unwrap();
        let read = history_at(&db, "ig").await.unwrap();
        let gains: Vec<_> = read
            .accounts
            .iter()
            .map(|a| (a.totals.trades, a.totals.gain))
            .collect();
        assert_eq!(gains, [(1, 3.0), (0, 0.0)]);
        assert!(history_at(&db, "autre").await.unwrap().accounts.is_empty());
    }
}
