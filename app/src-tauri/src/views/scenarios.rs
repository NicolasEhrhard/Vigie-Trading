//! « Scénarios » of the sheet (PLAN-5 § 5.3): computing as the user types, saving a version
//! when asked, and comparing what was assumed with today.

use std::collections::BTreeMap;

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::repo;
use crate::domain::bilan::paris_day;
use crate::domain::scenarios::{self, Case, Outcome, CODES};
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::state::AppState;
use crate::views::fiche;

/// Beyond this gap between the saved price and what the series now says of the same day, the
/// series was adjusted (a split): the two cannot be compared.
const ADJUSTED: f64 = 0.2;

/// The last quotation of the chosen exchange.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    source: String,
    symbol: String,
    exchange: String,
    currency: String,
    price: f64,
    ts: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    cases: Vec<Case>,
    horizon: NaiveDate,
    /// The reference price; typed by hand without a recent quotation.
    price: f64,
    /// Whether the price is the one of the quotation.
    quoted: bool,
    /// Only used without any quotation.
    currency: Option<String>,
    note: Option<String>,
}

/// The move of the price, computed without reading anything.
#[tauri::command]
pub fn scenario_preview(cases: Vec<Case>, price: f64) -> Result<Outcome, AppError> {
    scenarios::evaluate(&cases, price)
}

async fn series(state: &AppState, isin: &str) -> Result<Option<(Quote, Vec<Candle>)>, AppError> {
    let Some(series) = fiche::chart_series(&state.db, isin).await? else {
        return Ok(None);
    };
    let candles = state
        .market
        .cached(&series.source, &series.symbol, Interval::D1)
        .await?;
    let (source, symbol) = (series.source.clone(), series.symbol.clone());
    let currency = state
        .db
        .call(move |conn| repo::source_currency(conn, &source, &symbol))
        .await?;
    // Binance pairs are quoted in euros.
    let currency = currency.unwrap_or_else(|| "EUR".into());
    Ok(candles.last().map(|last| {
        (
            Quote {
                source: series.source.clone(),
                symbol: series.symbol.clone(),
                exchange: series.label.clone(),
                currency,
                price: last.c,
                ts: last.t,
            },
            candles.clone(),
        )
    }))
}

#[tauri::command]
pub async fn scenario_quote(
    state: State<'_, AppState>,
    isin: String,
) -> Result<Option<Quote>, AppError> {
    Ok(series(&state, &isin).await?.map(|(quote, _)| quote))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    id: i64,
    revision: i64,
    created_at: i64,
    horizon: NaiveDate,
    currency: String,
    exchange: String,
    source: String,
    symbol: String,
    price: f64,
    price_ts: i64,
    quoted: bool,
    note: Option<String>,
    cases: Vec<Case>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome_day: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome_close: Option<f64>,
}

fn saved(conn: &Connection, isin: &str) -> Result<Vec<Saved>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, revision, created_at, horizon, currency, exchange, source, symbol, price,
                price_ts, price_origin, note, outcome_day, outcome_close
         FROM scenario_sets WHERE isin = ?1 ORDER BY revision DESC",
    )?;
    let mut sets = statement
        .query_map(params![isin], |row| {
            Ok(Saved {
                id: row.get(0)?,
                revision: row.get(1)?,
                created_at: row.get(2)?,
                horizon: row.get::<_, String>(3)?.parse().unwrap_or_default(),
                currency: row.get(4)?,
                exchange: row.get(5)?,
                source: row.get(6)?,
                symbol: row.get(7)?,
                price: row.get(8)?,
                price_ts: row.get(9)?,
                quoted: row.get::<_, String>(10)? == "QUOTE",
                note: row.get(11)?,
                cases: Vec::new(),
                outcome_day: row
                    .get::<_, Option<String>>(12)?
                    .and_then(|day| day.parse().ok()),
                outcome_close: row.get(13)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for set in &mut sets {
        let mut statement = conn.prepare(
            "SELECT code, price, probability_bp, reason, eps, multiple
             FROM scenario_cases WHERE set_id = ?1",
        )?;
        let found: BTreeMap<String, Case> = statement
            .query_map(params![set.id], |row| {
                Ok((
                    row.get(0)?,
                    Case {
                        price: row.get(1)?,
                        probability_bp: row.get(2)?,
                        reason: row.get(3)?,
                        eps: row.get(4)?,
                        multiple: row.get(5)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        set.cases = CODES
            .iter()
            .filter_map(|code| found.get(code.as_str()).cloned())
            .collect();
    }
    Ok(sets)
}

/// Writes a new version after `base` (0 for the first), or refuses when another was saved
/// in between. The figures are checked again here.
fn save(
    conn: &mut Connection,
    isin: &str,
    input: &Input,
    quote: Option<&Quote>,
    base: i64,
    now: i64,
) -> Result<i64, AppError> {
    let invalid = |text: &str| AppError::Invalid(text.into());
    scenarios::evaluate(&input.cases, input.price)?;
    let today = paris_day(now).ok_or_else(|| invalid("Date incorrecte."))?;
    if input.horizon <= today {
        return Err(invalid("L'échéance doit être dans le futur."));
    }
    if input.note.as_ref().is_some_and(|note| note.len() > 4_000) {
        return Err(invalid("La note est trop longue."));
    }
    let (currency, exchange, source, symbol, price_ts) = match quote {
        Some(quote) => (
            quote.currency.clone(),
            quote.exchange.clone(),
            quote.source.clone(),
            quote.symbol.clone(),
            if input.quoted { quote.ts } else { now },
        ),
        None => {
            let currency = input
                .currency
                .as_deref()
                .map(str::trim)
                .filter(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()))
                .ok_or_else(|| invalid("Indique la devise du cours saisi."))?
                .to_ascii_uppercase();
            (currency, "Saisie".into(), String::new(), String::new(), now)
        }
    };
    let tx = conn.transaction()?;
    let last: i64 = tx.query_row(
        "SELECT COALESCE(MAX(revision), 0) FROM scenario_sets WHERE isin = ?1",
        params![isin],
        |row| row.get(0),
    )?;
    if last != base {
        return Err(invalid(
            "Une autre version a été enregistrée entre-temps : recharge avant d'enregistrer.",
        ));
    }
    // A price typed by hand is never presented as a quotation.
    let origin = if input.quoted && quote.is_some_and(|quote| quote.price == input.price) {
        "QUOTE"
    } else {
        "MANUAL"
    };
    tx.execute(
        "INSERT INTO scenario_sets(isin, revision, created_at, horizon, currency, exchange,
            source, symbol, price, price_ts, price_origin, note)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            isin,
            last + 1,
            now,
            input.horizon.to_string(),
            currency,
            exchange,
            source,
            symbol,
            input.price,
            price_ts,
            origin,
            input.note
        ],
    )?;
    let set = tx.last_insert_rowid();
    for (code, case) in CODES.iter().zip(&input.cases) {
        tx.execute(
            "INSERT INTO scenario_cases(set_id, code, price, probability_bp, reason, eps, multiple)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                set,
                code.as_str(),
                case.final_price(),
                case.probability_bp,
                case.reason,
                case.eps,
                case.multiple
            ],
        )?;
    }
    tx.commit()?;
    Ok(last + 1)
}

#[tauri::command]
pub async fn scenario_save(
    state: State<'_, AppState>,
    isin: String,
    input: Input,
    base_revision: i64,
) -> Result<i64, AppError> {
    let quote = series(&state, &isin).await?.map(|(quote, _)| quote);
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| save(conn, &isin, &input, quote.as_ref(), base_revision, now))
        .await
}

/// A saved version next to today.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    #[serde(flatten)]
    saved: Saved,
    at_creation: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    today: Option<Outcome>,
    /// Why there is no comparison with today.
    #[serde(skip_serializing_if = "Option::is_none")]
    blocked: Option<&'static str>,
    /// Days between the horizon and the close kept for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome_delay: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    revision: i64,
    versions: Vec<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<Quote>,
}

fn closes_by_day(candles: &[Candle]) -> BTreeMap<NaiveDate, f64> {
    candles
        .iter()
        .filter_map(|candle| Some((paris_day(candle.t)?, candle.c)))
        .collect()
}

/// Why the saved price cannot be set against the series of today.
fn blocked(
    set: &Saved,
    quote: Option<&Quote>,
    closes: &BTreeMap<NaiveDate, f64>,
) -> Option<&'static str> {
    let Some(quote) = quote else {
        return Some("aucune cotation récente");
    };
    if quote.currency != set.currency {
        return Some("la place choisie cote dans une autre devise");
    }
    // Only a price taken from this very series can be checked against it.
    if set.quoted && (&set.source, &set.symbol) == (&quote.source, &quote.symbol) {
        let then = paris_day(set.price_ts).and_then(|day| closes.get(&day));
        // The candle of the day of creation may have closed elsewhere than it was then.
        if then.is_some_and(|then| (then / set.price - 1.0).abs() > ADJUSTED) {
            return Some("les cours passés ont été ajustés (division probable)");
        }
    }
    None
}

/// Freezes the first finished close at or after the horizon, once.
fn freeze(
    conn: &Connection,
    set: &mut Saved,
    closes: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> Result<(), AppError> {
    if set.outcome_day.is_some() || set.horizon >= today {
        return Ok(());
    }
    if let Some((&day, &close)) = closes.range(set.horizon..today).next() {
        conn.execute(
            "UPDATE scenario_sets SET outcome_day = ?2, outcome_close = ?3
             WHERE id = ?1 AND outcome_day IS NULL",
            params![set.id, day.to_string(), close],
        )?;
        (set.outcome_day, set.outcome_close) = (Some(day), Some(close));
    }
    Ok(())
}

fn history(
    conn: &Connection,
    isin: &str,
    quote: Option<Quote>,
    closes: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> Result<History, AppError> {
    let mut versions = Vec::new();
    for mut set in saved(conn, isin)? {
        let blocked = blocked(&set, quote.as_ref(), closes);
        if blocked.is_none()
            && quote
                .as_ref()
                .is_some_and(|quote| (&quote.source, &quote.symbol) == (&set.source, &set.symbol))
        {
            freeze(conn, &mut set, closes, today)?;
        }
        let at_creation = scenarios::evaluate(&set.cases, set.price)?;
        let now = match (&quote, blocked) {
            (Some(quote), None) => scenarios::evaluate(&set.cases, quote.price).ok(),
            _ => None,
        };
        versions.push(Version {
            outcome_delay: set.outcome_day.map(|day| (day - set.horizon).num_days()),
            at_creation,
            today: now,
            blocked,
            saved: set,
        });
    }
    Ok(History {
        revision: versions.first().map_or(0, |version| version.saved.revision),
        versions,
        quote,
    })
}

#[tauri::command]
pub async fn scenario_history(
    state: State<'_, AppState>,
    isin: String,
) -> Result<History, AppError> {
    let found = series(&state, &isin).await?;
    let (quote, closes) = match found {
        Some((quote, candles)) => (Some(quote), closes_by_day(&candles)),
        None => (None, BTreeMap::new()),
    };
    let today = Utc::now().with_timezone(&Paris).date_naive();
    state
        .db
        .call(move |conn| history(conn, &isin, quote, &closes, today))
        .await
}

/// Erases every version of an instrument; the screen confirms first.
#[tauri::command]
pub async fn scenario_delete(state: State<'_, AppState>, isin: String) -> Result<usize, AppError> {
    state
        .db
        .call(move |conn| {
            Ok(conn.execute("DELETE FROM scenario_sets WHERE isin = ?1", params![isin])?)
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const ISIN: &str = "US0000000002";

    fn at(text: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(text)
            .unwrap()
            .timestamp()
    }

    fn input(price: f64) -> Input {
        let case = |price, probability_bp| Case {
            price: Some(price),
            eps: None,
            multiple: None,
            probability_bp,
            reason: None,
        };
        Input {
            cases: vec![case(80.0, 2_000), case(120.0, 5_000), case(150.0, 3_000)],
            horizon: "2027-12-14".parse().unwrap(),
            price,
            quoted: true,
            currency: None,
            note: None,
        }
    }

    fn quote(price: f64, currency: &str) -> Quote {
        Quote {
            source: "YAHOO".into(),
            symbol: "DEMO".into(),
            exchange: "Place fictive".into(),
            currency: currency.into(),
            price,
            ts: at("2026-12-11T16:00:00Z"),
        }
    }

    fn closes(values: &[(&str, f64)]) -> BTreeMap<NaiveDate, f64> {
        values
            .iter()
            .map(|(day, close)| (day.parse().unwrap(), *close))
            .collect()
    }

    #[tokio::test]
    async fn keeps_versions_and_refuses_a_concurrent_one() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let now = at("2026-12-14T12:00:00Z");
            let held = quote(100.0, "USD");
            assert_eq!(save(conn, ISIN, &input(100.0), Some(&held), 0, now)?, 1);
            assert!(save(conn, ISIN, &input(100.0), Some(&held), 0, now).is_err());
            assert_eq!(save(conn, ISIN, &input(100.0), Some(&held), 1, now + 1)?, 2);
            // The price moves: the targets and what was true then stay.
            let today: NaiveDate = "2026-12-20".parse().unwrap();
            let seen = history(
                conn,
                ISIN,
                Some(quote(140.0, "USD")),
                &closes(&[("2026-12-11", 100.0)]),
                today,
            )?;
            assert_eq!(seen.revision, 2);
            let last = &seen.versions[0];
            assert!(last.saved.quoted);
            assert_eq!(last.saved.price, 100.0);
            assert!((last.at_creation.expected_pct - 21.0).abs() < 1e-9);
            assert_eq!(last.today.as_ref().unwrap().loss_probability_bp, 7_000);
            assert_eq!(last.saved.cases[2].price, Some(150.0));
            // Another currency: no comparison.
            let other = history(conn, ISIN, Some(quote(90.0, "EUR")), &closes(&[]), today)?;
            assert!(other.versions[0].today.is_none() && other.versions[0].blocked.is_some());
            // A split changed the closes of the past.
            let split = history(
                conn,
                ISIN,
                Some(quote(52.0, "USD")),
                &closes(&[("2026-12-11", 50.0)]),
                today,
            )?;
            assert!(split.versions[0].blocked.is_some());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn freezes_the_first_close_from_the_horizon_and_marks_a_typed_price() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let now = at("2026-12-14T12:00:00Z");
            let mut typed = input(101.0);
            typed.quoted = false;
            save(conn, ISIN, &typed, Some(&quote(100.0, "USD")), 0, now)?;
            let series = closes(&[
                ("2027-12-13", 90.0),
                ("2027-12-15", 130.0),
                ("2027-12-16", 140.0),
            ]);
            let today: NaiveDate = "2027-12-20".parse().unwrap();
            let seen = history(conn, ISIN, Some(quote(140.0, "USD")), &series, today)?;
            let version = &seen.versions[0];
            assert!(!version.saved.quoted);
            assert_eq!(version.saved.outcome_close, Some(130.0));
            assert_eq!(version.outcome_delay, Some(1));
            // Frozen: a later series does not change it.
            let later = closes(&[("2027-12-15", 1.0)]);
            let again = history(conn, ISIN, Some(quote(140.0, "USD")), &later, today)?;
            assert_eq!(again.versions[0].saved.outcome_close, Some(130.0));
            // Without any quotation, a currency is needed.
            let mut alone = input(100.0);
            assert!(save(conn, "XX", &alone, None, 0, now).is_err());
            alone.currency = Some("eur".into());
            assert_eq!(save(conn, "XX", &alone, None, 0, now)?, 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
