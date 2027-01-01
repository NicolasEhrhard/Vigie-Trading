//! The connection of the bank, as its form drives it (PLAN-19, lot 178), and what was read of its
//! accounts (lot 179).

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Months, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::bourso::link::{kept, Choice, Known, Step};
use crate::bourso::StopView;
use crate::db::bank::{self, Operation};
use crate::domain::banque::{classify, merchant, month, month_of, Kind, Spending};
use crate::error::AppError;
use crate::state::AppState;

/// How far back the curve of a balance goes.
const CURVE: Months = Months::new(3);

#[derive(Debug, PartialEq, Serialize)]
pub struct Point {
    pub day: String,
    /// At the end of the day.
    pub value: f64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct OperationView {
    pub id: String,
    pub day: String,
    pub amount: f64,
    pub label: String,
    /// Of a spending, the one that counts; else the one of the bank.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// `IN`, `SPENT`, `ASIDE`, `INNER` or `LEFT`.
    pub kind: &'static str,
    /// The person chose its category.
    pub chosen: bool,
    pub pending: bool,
}

/// What was read of an account followed.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub label: String,
    pub balance: f64,
    /// The day it was read.
    pub day: String,
    pub curve: Vec<Point>,
    /// What came in and what was spent during the month of that day, booked.
    pub came_in: f64,
    pub spent: f64,
    /// The latest first.
    pub operations: Vec<OperationView>,
}

/// The balance at the end of each day, back from the one read. It starts at the oldest operation
/// known: what the balance was before is not.
fn curve(balance: f64, end: NaiveDate, operations: &[Operation]) -> Vec<Point> {
    let booked: Vec<&Operation> = operations
        .iter()
        .filter(|one| !one.pending && one.day <= end)
        .collect();
    let Some(oldest) = booked.iter().map(|one| one.day).min() else {
        return Vec::new();
    };
    let start = oldest.max(end.checked_sub_months(CURVE).unwrap_or(oldest));
    let mut points = Vec::new();
    let (mut value, mut day) = (balance, end);
    loop {
        points.push(Point {
            day: day.to_string(),
            value: (value * 100.0).round() / 100.0,
        });
        if day <= start {
            break;
        }
        value -= booked
            .iter()
            .filter(|one| one.day == day)
            .map(|one| one.amount)
            .sum::<f64>();
        let Some(before) = day.pred_opt() else { break };
        day = before;
    }
    points.reverse();
    points
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankView {
    /// Those already read.
    pub accounts: Vec<AccountView>,
    /// The categories known, to choose from.
    pub categories: Vec<String>,
    pub reading: bool,
}

/// An account followed, as the base holds it.
struct Held {
    id: String,
    label: String,
    balance: f64,
    /// The day it was read.
    day: NaiveDate,
}

/// The accounts followed and already read, their operations, and what each one is.
struct Sorted {
    accounts: Vec<Held>,
    operations: Vec<Vec<Operation>>,
    kinds: Vec<Vec<Kind>>,
    chosen: BTreeMap<String, Option<String>>,
}

fn sorted(conn: &Connection) -> Result<Sorted, AppError> {
    let (mut accounts, mut operations) = (Vec::new(), Vec::new());
    for account in kept(conn)?.into_iter().filter(|account| account.followed) {
        if let (Some((balance, _)), Some(day)) = (
            bank::latest(conn, &account.id)?,
            bank::last_day(conn, &account.id)?,
        ) {
            operations.push(bank::operations(conn, &account.id)?);
            accounts.push(Held {
                id: account.id,
                label: account.label,
                balance,
                day,
            });
        }
    }
    let chosen = bank::categories(conn)?;
    let kinds = classify(&operations, &bank::broker_movements(conn)?, &chosen);
    Ok(Sorted {
        accounts,
        operations,
        kinds,
        chosen,
    })
}

impl Sorted {
    fn view_of(&self, operation: &Operation, kind: &Kind) -> OperationView {
        let (name, category) = match kind {
            Kind::In => ("IN", operation.category.clone()),
            Kind::Spent(category) => ("SPENT", Some(category.clone())),
            Kind::Aside => ("ASIDE", operation.category.clone()),
            Kind::Inner => ("INNER", operation.category.clone()),
            Kind::Left => ("LEFT", operation.category.clone()),
        };
        OperationView {
            id: operation.id.clone(),
            day: operation.day.to_string(),
            amount: operation.amount,
            label: operation.label.clone(),
            category,
            kind: name,
            chosen: operation.amount < 0.0 && self.chosen.contains_key(&merchant(&operation.label)),
            pending: operation.pending,
        }
    }

    /// Every category a spending has, by the bank or by the person.
    fn categories(&self) -> Vec<String> {
        let names: BTreeSet<&String> = self
            .kinds
            .iter()
            .flatten()
            .filter_map(|kind| match kind {
                Kind::Spent(category) => Some(category),
                _ => None,
            })
            .chain(self.chosen.values().flatten())
            // A choice hides the one of the bank: it must still be there to come back to.
            .chain(
                self.operations
                    .iter()
                    .flatten()
                    .filter(|one| one.amount < 0.0)
                    .filter_map(|one| one.category.as_ref()),
            )
            .collect();
        names.into_iter().cloned().collect()
    }
}

fn accounts(sorted: &Sorted) -> Vec<AccountView> {
    let each = sorted.operations.iter().zip(&sorted.kinds);
    sorted
        .accounts
        .iter()
        .zip(each)
        .map(|(account, (operations, kinds))| {
            let of_month = |keep: fn(&Kind) -> bool| {
                operations
                    .iter()
                    .zip(kinds)
                    .filter(|(one, kind)| {
                        !one.pending && month_of(one.day) == month_of(account.day) && keep(kind)
                    })
                    .map(|(one, _)| one.amount.abs())
                    .sum::<f64>()
            };
            AccountView {
                id: account.id.clone(),
                label: account.label.clone(),
                balance: account.balance,
                day: account.day.to_string(),
                curve: curve(account.balance, account.day, operations),
                came_in: of_month(|kind| *kind == Kind::In),
                spent: of_month(|kind| matches!(kind, Kind::Spent(_))),
                operations: operations
                    .iter()
                    .zip(kinds)
                    .map(|(one, kind)| sorted.view_of(one, kind))
                    .collect(),
            }
        })
        .collect()
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ShareView {
    pub category: String,
    pub amount: f64,
    /// What it usually is by the same day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual: Option<f64>,
}

/// A month of spending, over every account followed.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingView {
    /// Its first day.
    pub month: String,
    /// The last day counted.
    pub until: u32,
    /// Whether the month is not over.
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    pub total: f64,
    /// The mean of the three months before by the same day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual: Option<f64>,
    pub curve: Vec<f64>,
    pub usual_curve: Vec<f64>,
    pub shares: Vec<ShareView>,
    pub operations: Vec<OperationView>,
    pub categories: Vec<String>,
}

/// `None` before the first reading. A month out of those known gives the nearest one.
fn spending(sorted: &Sorted, asked: Option<NaiveDate>) -> Option<SpendingView> {
    let read = sorted.accounts.iter().map(|account| account.day).max()?;
    let booked = || {
        sorted
            .operations
            .iter()
            .flatten()
            .zip(sorted.kinds.iter().flatten())
            .filter(|(one, _)| !one.pending)
    };
    // An account opened later had nothing before: the oldest one says what is known.
    let since = sorted
        .operations
        .iter()
        .filter_map(|list| {
            list.iter()
                .filter(|one| !one.pending)
                .map(|one| one.day)
                .min()
        })
        .min()
        .unwrap_or(read);
    let all: Vec<Spending> = booked()
        .filter_map(|(one, kind)| match kind {
            Kind::Spent(category) => Some(Spending {
                day: one.day,
                amount: -one.amount,
                category: category.clone(),
            }),
            _ => None,
        })
        .collect();
    let (first, last) = (month_of(since), month_of(read));
    let shown = month_of(asked.unwrap_or(read)).clamp(first.min(last), last);
    let found = month(&all, shown, since, read);
    Some(SpendingView {
        month: shown.to_string(),
        until: found.until,
        running: shown == last,
        previous: (shown > first)
            .then(|| shown.checked_sub_months(Months::new(1)))
            .flatten()
            .map(|day| day.to_string()),
        next: (shown < last).then(|| (shown + Months::new(1)).to_string()),
        total: found.total,
        usual: found.usual,
        curve: found.curve,
        usual_curve: found.usual_curve,
        shares: found
            .shares
            .into_iter()
            .map(|share| ShareView {
                category: share.category,
                amount: share.amount,
                usual: share.usual,
            })
            .collect(),
        operations: booked()
            .filter(|(one, kind)| matches!(kind, Kind::Spent(_)) && month_of(one.day) == shown)
            .map(|(one, kind)| sorted.view_of(one, kind))
            .collect(),
        categories: sorted.categories(),
    })
}

/// The sum of the accounts followed; absent before the first reading.
pub(crate) fn balance(conn: &Connection) -> Result<Option<f64>, AppError> {
    let mut sum = None;
    for account in kept(conn)?.iter().filter(|account| account.followed) {
        if let Some((balance, _)) = bank::latest(conn, &account.id)? {
            sum = Some(sum.unwrap_or(0.0) + balance);
        }
    }
    Ok(sum)
}

#[tauri::command]
pub async fn bank_view(state: State<'_, AppState>) -> Result<BankView, AppError> {
    let sorted = state.db.call(|conn| sorted(conn)).await?;
    Ok(BankView {
        reading: state.bourso.is_reading(),
        accounts: accounts(&sorted),
        categories: sorted.categories(),
    })
}

/// `month`: any day of it; the latest one without.
#[tauri::command]
pub async fn bank_spending(
    state: State<'_, AppState>,
    month: Option<NaiveDate>,
) -> Result<Option<SpendingView>, AppError> {
    let sorted = state.db.call(|conn| sorted(conn)).await?;
    Ok(spending(&sorted, month))
}

/// What the person says of a merchant.
#[derive(Debug, Deserialize)]
#[serde(tag = "as", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Said {
    Category {
        name: String,
    },
    NotSpent,
    /// Back to what the bank and the brokers say.
    Automatic,
}

fn categorise(conn: &Connection, label: &str, said: &Said) -> Result<(), AppError> {
    let merchant = merchant(label);
    match said {
        Said::Category { name } if name.trim().is_empty() => {
            Err(AppError::Invalid("Cette catégorie n'a pas de nom.".into()))
        }
        Said::Category { name } => bank::categorise(conn, &merchant, Some(name.trim())),
        Said::NotSpent => bank::categorise(conn, &merchant, None),
        Said::Automatic => bank::uncategorise(conn, &merchant),
    }
}

/// Chooses what every operation of the merchant of `label` is. Nothing changes at the bank.
#[tauri::command]
pub async fn bank_categorise(
    state: State<'_, AppState>,
    label: String,
    said: Said,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| categorise(conn, &label, &said))
        .await
}

#[tauri::command]
pub async fn bank_known(state: State<'_, AppState>) -> Result<Known, AppError> {
    state.bourso.known().await
}

/// Sends the password, once. Without a number, the one kept is used.
#[tauri::command]
pub async fn bank_login(
    state: State<'_, AppState>,
    number: Option<String>,
    password: String,
) -> Result<Step, StopView> {
    state.bourso.login(number, password).await
}

/// Answers once the phone confirmed, or the delay is over.
#[tauri::command]
pub async fn bank_confirm(state: State<'_, AppState>) -> Result<Step, StopView> {
    state.bourso.confirm().await
}

#[tauri::command]
pub async fn bank_cancel(state: State<'_, AppState>) -> Result<(), AppError> {
    state.bourso.cancel();
    Ok(())
}

/// The accounts of the open session, to change the ones followed.
#[tauri::command]
pub async fn bank_accounts(state: State<'_, AppState>) -> Result<Vec<Choice>, StopView> {
    state.bourso.accounts().await
}

#[tauri::command]
pub async fn bank_choose(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), StopView> {
    state.bourso.choose(&ids).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{bank::Reading, repo, Db};

    fn operation(id: &str, day: &str, amount: f64, pending: bool) -> Operation {
        Operation {
            id: id.into(),
            day: day.parse().unwrap(),
            amount,
            label: format!("ACHAT {id}"),
            category: None,
            pending,
        }
    }

    #[test]
    fn the_curve_ends_on_the_balance_read() {
        let operations = [
            operation("p", "2026-12-31", -5.0, true),
            operation("3", "2026-12-31", -10.0, false),
            operation("2", "2026-12-29", 100.0, false),
            operation("1", "2026-12-28", -1.1, false),
        ];
        let points = curve(200.0, "2027-01-01".parse().unwrap(), &operations);
        let points: Vec<(&str, f64)> = points.iter().map(|p| (p.day.as_str(), p.value)).collect();
        // The oldest day says what its operation left; nothing is said of before.
        assert_eq!(
            points,
            [
                ("2026-12-28", 110.0),
                ("2026-12-29", 210.0),
                ("2026-12-30", 210.0),
                ("2026-12-31", 200.0),
                ("2027-01-01", 200.0),
            ]
        );
        // Three months at most, whatever is older.
        let old = [operation("1", "2026-05-01", -1.0, false)];
        let points = curve(200.0, "2027-01-01".parse().unwrap(), &old);
        assert_eq!(points[0].day, "2026-10-01");
        assert!(curve(200.0, "2027-01-01".parse().unwrap(), &[]).is_empty());
    }

    #[tokio::test]
    async fn the_month_counts_what_is_booked_and_an_unticked_account_is_not_shown() {
        let db = Db::open_in_memory().unwrap();
        let views = db
            .call(|conn| {
                repo::setting_set(
                    conn,
                    "bourso.comptes",
                    r#"[{"id":"a","kind":"cav","label":"Compte courant","followed":true},
                        {"id":"b","kind":"livret-a","label":"Livret A","followed":false},
                        {"id":"c","kind":"ldd","label":"LDDS","followed":true}]"#,
                )?;
                for account in ["a", "b"] {
                    let reading = Reading {
                        account: account.into(),
                        balance: 50.0,
                        from: "2026-12-01".parse().unwrap(),
                        operations: vec![
                            operation("1", "2026-11-30", -7.0, false),
                            operation("2", "2026-12-02", 30.0, false),
                            operation("3", "2026-12-03", -4.0, false),
                            operation("4", "2026-12-04", -2.0, false),
                            operation("p", "2026-12-04", -9.0, true),
                        ],
                    };
                    bank::store(conn, &reading, "2026-12-04".parse().unwrap(), 1)?;
                }
                Ok(accounts(&sorted(conn)?))
            })
            .await
            .unwrap();
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].label, "Compte courant");
        assert_eq!((views[0].came_in, views[0].spent), (30.0, 6.0));
        let ids: Vec<&str> = views[0].operations.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["p", "4", "3", "2", "1"]);
        assert_eq!(views[0].curve.last().unwrap().value, 50.0);
    }

    #[tokio::test]
    async fn a_choice_follows_the_merchant_and_leaves_the_rest() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            repo::setting_set(
                conn,
                "bourso.comptes",
                r#"[{"id":"a","kind":"cav","label":"Compte courant","followed":true}]"#,
            )?;
            conn.execute(
                "INSERT INTO accounts(id, kind, label) VALUES('x', 'PEA', 'x')",
                [],
            )?;
            // Found at Trade Republic: put aside, whatever the bank calls it.
            conn.execute(
                r#"INSERT INTO transactions(id, account_id, ts, kind, flow, broker_type, amount, raw)
                   VALUES('t', 'x', unixepoch('2026-12-03 12:00'), 'IGNORE', 'DEPOSIT', 'TRANSFER_INBOUND', 200,
                          '{"counterparty_iban":"FR7640618000"}')"#,
                [],
            )?;
            let mut operations = vec![
                operation("1", "2026-11-30", -7.0, false),
                operation("2", "2026-12-02", -30.0, false),
                operation("3", "2026-12-03", -4.0, false),
                operation("4", "2026-12-02", -200.0, false),
                operation("p", "2026-12-04", -9.0, true),
            ];
            operations[1].label = "CARTE 01/12 GARE".into();
            operations[2].label = "CARTE 02/12 GARE".into();
            operations[2].category = Some("Transports".into());
            operations[3].label = "VIR TR".into();
            let reading = Reading {
                account: "a".into(),
                balance: 50.0,
                from: "2026-11-01".parse().unwrap(),
                operations,
            };
            bank::store(conn, &reading, "2026-12-04".parse().unwrap(), 1)?;

            let now = spending(&sorted(conn)?, None).unwrap();
            assert_eq!((now.total, now.until, now.running), (34.0, 4, true));
            assert_eq!(now.previous.as_deref(), Some("2026-11-01"));
            assert_eq!((now.next, now.usual), (None, None));
            let names: Vec<&str> = now.shares.iter().map(|s| s.category.as_str()).collect();
            assert_eq!(names, ["À classer", "Transports"]);

            let named = Said::Category {
                name: " Trajets ".into(),
            };
            categorise(conn, "CARTE 05/06 GARE", &named)?;
            let now = spending(&sorted(conn)?, None).unwrap();
            assert_eq!(now.shares.len(), 1);
            assert_eq!(
                (now.shares[0].category.as_str(), now.shares[0].amount),
                ("Trajets", 34.0)
            );
            assert!(now.operations.iter().all(|one| one.chosen));
            assert!(now.categories.contains(&"Transports".to_owned()));

            categorise(conn, "CARTE GARE", &Said::NotSpent)?;
            assert_eq!(spending(&sorted(conn)?, None).unwrap().total, 0.0);
            categorise(conn, "CARTE GARE", &Said::Automatic)?;
            assert_eq!(spending(&sorted(conn)?, None).unwrap().total, 34.0);

            // A month that is not known gives the nearest one.
            let old = spending(&sorted(conn)?, Some("2020-01-15".parse().unwrap())).unwrap();
            assert_eq!((old.month.as_str(), old.total), ("2026-11-01", 7.0));
            assert_eq!((old.previous, old.next.as_deref()), (None, Some("2026-12-01")));

            bank::forget(conn)?;
            assert!(spending(&sorted(conn)?, None).is_none());
            assert!(bank::categories(conn)?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }
}
