//! What the screens show of the contracts of life insurance of a connection (PLAN-14 D6, PLAN-15
//! § 2): what they are worth now, what was paid into them, and every operation.
//!
//! Two gains, never mixed. That of a support is against the average price paid for it. That of the
//! account is what it is worth against what was paid in: the fees and what was sold are in it. A
//! contract added before PLAN-15, from the Excel file, has only the first until its statement of
//! situation is given.

use std::collections::{BTreeMap, HashMap};

use chrono::{NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::commands::{day_spark_points, today, SourceView};
use crate::db::insurance::{self, Contract, Statement};
use crate::db::{quotes, repo};
use crate::domain::insurance::{self as figures, Daily, Line, Operation, Worth};
use crate::domain::perf::{end_of_day, PeriodGain};
use crate::error::AppError;
use crate::state::AppState;
use crate::sync;

/// A figure of a day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub day: NaiveDate,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gain {
    pub amount: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

impl Gain {
    fn of((amount, paid): (f64, f64)) -> Self {
        Self {
            amount,
            pct: (paid > 1e-9).then(|| amount / paid * 100.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Support {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isin: Option<String>,
    /// `FUND`, `REAL_ESTATE` or `EURO`.
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    /// The day of the price; for a line without units, that of the statement.
    pub price_day: NaiveDate,
    /// The price is one of the market, not that of the statement.
    pub from_market: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<Gain>,
    /// The price of one unit through time, or the amount of a line without units: the closes of
    /// the market when they agree with the statement, else the statements.
    pub history: Vec<Point>,
    /// The history is made of closes of the market, not of statements.
    pub history_from_market: bool,
    /// The exchanges its candles can be read at, and the one chosen for the chart.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fee {
    pub year: i32,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MovementView {
    pub name: String,
    pub isin: Option<String>,
    pub amount: f64,
    pub price: Option<f64>,
    pub units: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OperationView {
    pub day: NaiveDate,
    /// `DEPOSIT`, `SWITCH` or `FEE`.
    pub kind: &'static str,
    pub label: String,
    pub gross: f64,
    pub movements: Vec<MovementView>,
}

/// What the operations of a contract say since it was opened.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    pub paid: f64,
    /// No withdrawal is read yet: a statement that lists one is refused.
    pub withdrawn: f64,
    /// Against what was paid in.
    pub gain: Gain,
    /// The latest year first.
    pub fees: Vec<Fee>,
    /// The latest first.
    pub operations: Vec<OperationView>,
    /// What the contract was worth, and what had been paid into it, day by day.
    pub value: Vec<Point>,
    pub payments: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractView {
    pub id: i64,
    pub product: String,
    /// The end of its number, enough to tell it from another.
    pub number: String,
    /// The day of its last statement.
    pub day: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened_on: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eight_years: Option<NaiveDate>,
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<Gain>,
    pub supports: Vec<Support>,
    /// What it was worth at each statement.
    pub statements: Vec<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<Account>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsuranceView {
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<Gain>,
    /// The gain of all the contracts against what was paid into them, with the sum paid; only
    /// when the operations of every one are known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<Gain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paid: Option<f64>,
    pub contracts: Vec<ContractView>,
    /// The gains by period and the value day by day, all contracts together; empty as `account`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub periods: Vec<PeriodGain>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<Point>,
}

/// The number of a contract, but for its last four characters.
pub fn masked(number: &str) -> String {
    let count = number.chars().count();
    // A number this short would be told whole.
    let hidden = if count > 6 { count - 4 } else { count };
    format!("•••{}", number.chars().skip(hidden).collect::<String>())
}

type Closes = BTreeMap<NaiveDate, f64>;

/// The same support from one statement to the next: its ISIN, else its name.
fn same(a: &Line, b: &Line) -> bool {
    match (&a.isin, &b.isin) {
        (Some(a), Some(b)) => a == b,
        (None, None) => a.name == b.name,
        _ => false,
    }
}

/// The points, and whether they are those of the market.
fn history(line: &Line, statements: &[Statement], closes: &Closes) -> (Vec<Point>, bool) {
    if line
        .units
        .is_some_and(|units| figures::agrees(&units, closes))
    {
        let points = closes
            .iter()
            .map(|(day, value)| Point {
                day: *day,
                value: *value,
            })
            .collect();
        return (points, true);
    }
    let points = statements
        .iter()
        .filter_map(|statement| {
            let mut lines = statement.lines.iter().filter(|one| same(one, line));
            let value = match line.units {
                Some(_) => lines.find_map(|one| one.units)?.price,
                None => lines.map(|one| one.amount).reduce(|a, b| a + b)?,
            };
            Some(Point {
                day: statement.day,
                value,
            })
        })
        .collect();
    (points, false)
}

fn account(
    operations: Vec<Operation>,
    statements: &[Statement],
    closes: &HashMap<String, Closes>,
    value: f64,
) -> Option<Account> {
    if operations.is_empty() {
        return None;
    }
    let paid = figures::paid(&operations);
    let dated: Vec<(NaiveDate, &[Line])> = statements
        .iter()
        .map(|statement| (statement.day, &statement.lines[..]))
        .collect();
    let daily = figures::curve(&operations, &dated, closes);
    let fees = figures::fees(&operations)
        .into_iter()
        .map(|(year, amount)| Fee { year, amount })
        .collect();
    let operations = operations
        .into_iter()
        .rev()
        .map(|one| OperationView {
            day: one.day,
            kind: one.kind.as_str(),
            label: one.label,
            gross: one.gross,
            movements: one
                .movements
                .into_iter()
                .map(|movement| MovementView {
                    name: movement.name,
                    isin: movement.isin,
                    amount: movement.amount,
                    price: movement.price,
                    units: movement.units,
                })
                .collect(),
        })
        .collect();
    Some(Account {
        paid,
        withdrawn: 0.0,
        gain: Gain::of((value - paid, paid)),
        fees,
        operations,
        value: daily
            .iter()
            .map(|one| Point {
                day: one.day,
                value: one.value,
            })
            .collect(),
        payments: daily
            .iter()
            .map(|one| Point {
                day: one.day,
                value: one.paid,
            })
            .collect(),
    })
}

fn contract_view(
    contract: Contract,
    statements: &[Statement],
    operations: Vec<Operation>,
    closes: &HashMap<String, Closes>,
) -> Option<(ContractView, Vec<Worth>)> {
    let last = statements.last()?;
    let none = Closes::new();
    let mut worths = Vec::new();
    let mut supports = Vec::new();
    for line in &last.lines {
        let closes = line
            .isin
            .as_ref()
            .and_then(|isin| closes.get(isin))
            .unwrap_or(&none);
        let worth = figures::worth(line, closes);
        worths.push(worth);
        let (history, history_from_market) = history(line, statements, closes);
        supports.push(Support {
            name: line.name.clone(),
            isin: line.isin.clone(),
            kind: line.kind.as_str(),
            units: line.units.map(|units| units.count),
            price: worth.price.map(|(price, _)| price),
            price_day: worth.price.map_or(last.day, |(_, day)| day),
            from_market: worth.from_market,
            cost: line.cost,
            value: worth.value,
            gain: worth.gain.map(Gain::of),
            history,
            history_from_market,
            sources: Vec::new(),
            chosen: None,
        });
    }
    let value = worths.iter().map(|worth| worth.value).sum();
    let view = ContractView {
        account: account(operations, statements, closes, value),
        id: contract.id,
        product: contract.product,
        number: masked(&contract.number),
        day: last.day,
        opened_on: contract.opened_on,
        eight_years: contract.opened_on.and_then(figures::eight_years),
        value,
        gain: figures::gain(&worths).map(Gain::of),
        supports,
        statements: statements
            .iter()
            .map(|statement| Point {
                day: statement.day,
                value: statement.total(),
            })
            .collect(),
    };
    Some((view, worths))
}

/// The contracts of a connection; `None` when it has none.
pub(crate) fn insurance_of(
    conn: &Connection,
    connection: &str,
) -> Result<Option<InsuranceView>, AppError> {
    let mut closes: HashMap<String, Closes> = HashMap::new();
    let mut contracts = Vec::new();
    let mut worths = Vec::new();
    for contract in insurance::contracts_of(conn, connection)? {
        let statements = insurance::statements_of(conn, contract.id)?;
        let held = statements.last().map_or(&[][..], |last| &last.lines[..]);
        let operations = insurance::operations_of(conn, contract.id)?;
        let sold = operations
            .iter()
            .flat_map(|one| &one.movements)
            .filter_map(|movement| movement.isin.as_ref());
        for isin in held
            .iter()
            .filter_map(|line| line.isin.as_ref())
            .chain(sold)
        {
            if !closes.contains_key(isin) {
                closes.insert(isin.clone(), quotes::closes(conn, isin)?);
            }
        }
        if let Some((view, mine)) = contract_view(contract, &statements, operations, &closes) {
            contracts.push(view);
            worths.extend(mine);
        }
    }
    Ok((!contracts.is_empty()).then(|| {
        let value: f64 = worths.iter().map(|worth| worth.value).sum();
        let paid: Option<f64> = contracts
            .iter()
            .map(|one| one.account.as_ref().map(|account| account.paid))
            .sum();
        InsuranceView {
            value,
            gain: figures::gain(&worths).map(Gain::of),
            account: paid.map(|paid| Gain::of((value - paid, paid))),
            paid,
            contracts,
            periods: Vec::new(),
            curve: Vec::new(),
        }
    }))
}

#[tauri::command]
pub async fn insurance_view(
    state: State<'_, AppState>,
    connection: String,
) -> Result<Option<InsuranceView>, AppError> {
    let today = today();
    state
        .db
        .call(move |conn| {
            let Some(mut view) = insurance_of(conn, &connection)? else {
                return Ok(None);
            };
            add_periods(&mut view, today);
            for support in view.contracts.iter_mut().flat_map(|one| &mut one.supports) {
                if let Some(isin) = &support.isin {
                    support.sources = repo::sources(conn, isin)?
                        .into_iter()
                        .map(SourceView::from)
                        .collect();
                    support.chosen = repo::chart_choice(conn, isin)?;
                }
            }
            Ok(Some(view))
        })
        .await
}

/// Only when the operations of every contract are known: a total of some of them would mislead.
fn add_periods(view: &mut InsuranceView, today: NaiveDate) {
    let curves: Option<Vec<Vec<Daily>>> = view
        .contracts
        .iter()
        .map(|contract| {
            let account = contract.account.as_ref()?;
            let days = account.value.iter().zip(&account.payments);
            Some(
                days.map(|(value, paid)| Daily {
                    day: value.day,
                    value: value.value,
                    paid: paid.value,
                })
                .collect(),
            )
        })
        .collect();
    let daily = figures::together(&curves.unwrap_or_default());
    view.periods = figures::periods(&daily, today, view.value);
    view.curve = daily
        .iter()
        .map(|one| Point {
            day: one.day,
            value: one.value,
        })
        .collect();
}

/// The prices of the day of what the contracts hold, by ISIN, for the small curves of the list.
/// One without a price today has none.
#[tauri::command]
pub async fn insurance_sparks(
    state: State<'_, AppState>,
    connection: String,
) -> Result<HashMap<String, Vec<f64>>, AppError> {
    let today = today();
    let followed = state
        .db
        .call(move |conn| {
            let mut found = HashMap::new();
            let view = insurance_of(conn, &connection)?;
            for support in view
                .iter()
                .flat_map(|view| &view.contracts)
                .flat_map(|one| &one.supports)
            {
                let Some(isin) = support.isin.as_ref().filter(|_| support.from_market) else {
                    continue;
                };
                let live = sync::quotes::latest(&quotes::closes(conn, isin)?);
                if let Some(live) = live.filter(|live| live.day == Some(today)) {
                    found.insert(isin.clone(), live);
                }
            }
            Ok(found)
        })
        .await?;
    let last_night = end_of_day(today.pred_opt().unwrap_or(today));
    let mut sparks = HashMap::new();
    for (isin, live) in followed {
        // One that fails does not take the others away.
        if live.previous_close > 0.0 {
            if let Ok(series) = sync::quotes::day_series(&state.db, &state.market, &isin).await {
                let now = Utc::now().timestamp();
                sparks.insert(isin, day_spark_points(&series, live, last_night, now));
            }
        }
    }
    Ok(sparks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::domain::insurance::{Kind, Units};

    const ISIN: &str = "IE00B4L5Y983";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn fund(on: &str, count: f64, price: f64) -> Line {
        Line {
            name: "Fonds inventé".into(),
            isin: Some(ISIN.into()),
            kind: Kind::Fund,
            units: Some(Units {
                count,
                price,
                day: day(on),
            }),
            amount: count * price,
            cost: Some(90.0),
        }
    }

    fn euros(amount: f64) -> Line {
        Line {
            name: "Fonds en euros inventé".into(),
            isin: None,
            kind: Kind::Euro,
            units: None,
            amount,
            cost: None,
        }
    }

    fn with_statements(conn: &Connection) -> Result<i64, AppError> {
        let id = insurance::contract_save(conn, "linxea", "10000002", "Contrat inventé")?;
        for (on, lines) in [
            (
                "2026-09-18",
                vec![fund("2026-09-18", 9.0, 95.0), euros(400.0)],
            ),
            (
                "2026-12-18",
                vec![fund("2026-12-18", 10.0, 100.0), euros(500.0)],
            ),
        ] {
            let statement = Statement {
                day: day(on),
                lines,
            };
            insurance::statement_save(conn, id, &statement, 1)?;
        }
        Ok(id)
    }

    #[tokio::test]
    async fn without_a_price_the_statement_gives_every_figure() {
        let db = Db::open_in_memory().unwrap();
        let view = db
            .call(|conn| {
                assert!(insurance_of(conn, "linxea")?.is_none());
                with_statements(conn)?;
                insurance_of(conn, "linxea")
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view.value, 1500.0);
        // 10 × (100 − 90) over 900 paid; the fund in euros is not in it.
        let gain = view.gain.unwrap();
        assert_eq!(gain.amount, 100.0);
        assert!((gain.pct.unwrap() - 100.0 / 9.0).abs() < 1e-9);
        let contract = &view.contracts[0];
        assert_eq!(contract.number, "•••0002");
        assert_eq!(contract.day, day("2026-12-18"));
        let values: Vec<f64> = contract.statements.iter().map(|p| p.value).collect();
        assert_eq!(values, [1255.0, 1500.0]);
        let histories: Vec<Vec<f64>> = contract
            .supports
            .iter()
            .map(|support| support.history.iter().map(|p| p.value).collect())
            .collect();
        assert_eq!(histories, [vec![95.0, 100.0], vec![400.0, 500.0]]);
        assert!(!contract.supports[0].from_market);
    }

    #[tokio::test]
    async fn the_market_moves_the_fund_and_nothing_else() {
        let db = Db::open_in_memory().unwrap();
        let view = db
            .call(|conn| {
                let id = with_statements(conn)?;
                insurance::set_opened_on(conn, id, Some(day("2021-05-14")))?;
                let closes = [
                    (day("2026-06-01"), 91.0),
                    (day("2026-12-18"), 100.2),
                    (day("2026-12-23"), 110.0),
                ];
                quotes::save(conn, ISIN, "X.PA|EUR", &closes)?;
                insurance_of(conn, "linxea")
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view.value, 1600.0);
        let contract = &view.contracts[0];
        assert_eq!(contract.eight_years, Some(day("2029-05-14")));
        assert_eq!(contract.supports[0].price_day, day("2026-12-23"));
        assert_eq!(contract.supports[0].history.len(), 3);
        assert!(contract.supports[0].history_from_market);
        assert!(!contract.supports[1].history_from_market);
        assert_eq!(contract.supports[1].value, 500.0);
        // The curve of the contract is that of its statements (D8).
        assert_eq!(contract.statements.last().unwrap().value, 1500.0);
    }

    #[test]
    fn a_number_is_never_told_whole() {
        assert_eq!(masked("10000002"), "•••0002");
        assert_eq!(masked("12345"), "•••");
        assert_eq!(masked(""), "•••");
    }
}
