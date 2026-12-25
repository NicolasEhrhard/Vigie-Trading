//! What the screens show of the contracts of life insurance of a connection (PLAN-14 D6 to D9):
//! what they are worth now, the gain on what they hold, and their statements.
//!
//! The gain is the one of the lines held now whose price paid is known. It is not the gain of the
//! contract since it was opened: the file says neither the payments nor what was sold.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::db::insurance::{self, Contract, Statement};
use crate::db::quotes;
use crate::domain::insurance::{self as figures, Line, Worth};
use crate::error::AppError;
use crate::state::AppState;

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
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsuranceView {
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<Gain>,
    pub contracts: Vec<ContractView>,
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

fn contract_view(
    contract: Contract,
    statements: &[Statement],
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
        });
    }
    let view = ContractView {
        id: contract.id,
        product: contract.product,
        number: masked(&contract.number),
        day: last.day,
        opened_on: contract.opened_on,
        eight_years: contract.opened_on.and_then(figures::eight_years),
        value: worths.iter().map(|worth| worth.value).sum(),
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
        for isin in held.iter().filter_map(|line| line.isin.as_ref()) {
            if !closes.contains_key(isin) {
                closes.insert(isin.clone(), quotes::closes(conn, isin)?);
            }
        }
        if let Some((view, mine)) = contract_view(contract, &statements, &closes) {
            contracts.push(view);
            worths.extend(mine);
        }
    }
    Ok((!contracts.is_empty()).then(|| InsuranceView {
        value: worths.iter().map(|worth| worth.value).sum(),
        gain: figures::gain(&worths).map(Gain::of),
        contracts,
    }))
}

#[tauri::command]
pub async fn insurance_view(
    state: State<'_, AppState>,
    connection: String,
) -> Result<Option<InsuranceView>, AppError> {
    state
        .db
        .call(move |conn| insurance_of(conn, &connection))
        .await
}

/// The day a contract was opened, typed by the person.
pub(crate) fn opening(day: NaiveDate, today: NaiveDate) -> Result<NaiveDate, AppError> {
    let first = NaiveDate::from_ymd_opt(1950, 1, 1).unwrap_or(NaiveDate::MIN);
    if day < first || day > today {
        return Err(AppError::Invalid(
            "La date d'ouverture du contrat doit être passée.".into(),
        ));
    }
    Ok(day)
}

#[tauri::command]
pub async fn insurance_opened_on(
    state: State<'_, AppState>,
    contract: i64,
    day: Option<NaiveDate>,
) -> Result<(), AppError> {
    let day = day
        .map(|day| opening(day, crate::commands::today()))
        .transpose()?;
    state
        .db
        .call(move |conn| insurance::set_opened_on(conn, contract, day))
        .await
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

    #[test]
    fn a_contract_was_opened_in_the_past() {
        let today = day("2026-12-25");
        assert!(opening(today, today).is_ok());
        assert!(opening(day("2026-12-26"), today).is_err());
        assert!(opening(day("0021-05-14"), today).is_err());
    }
}
