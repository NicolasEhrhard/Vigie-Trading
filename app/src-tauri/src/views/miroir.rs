//! Call of the Miroir view (PLAN-4 § 5.10): `mirror_get`. Everything is read from the cache.

use std::collections::{BTreeMap, HashMap};

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::commands::{read_entries, Entry};
use crate::db::repo;
use crate::db::Db;
use crate::domain::bilan::paris_day;
use crate::domain::compare::{self, Group, Passive};
use crate::domain::costs::Charge;
use crate::domain::cycles::{self, Cycles};
use crate::domain::mirror::{self, Line, Mirror};
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::YAHOO;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::bilan::BENCHMARKS;
use crate::views::fiche::{daily_closes, series_of};

const ALL_ACCOUNTS: &str = "ALL";
const SCOPES: [&str; 4] = [ALL_ACCOUNTS, "PEA", "CTO", "CRYPTO"];

/// What the database knows of the accounts of a scope.
struct Known {
    entries: Vec<Entry>,
    lines: Vec<Line>,
    charges: Vec<Charge>,
    /// Account kind, instrument, time and amount of the taxes withheld.
    withheld: Vec<(String, String, i64, f64)>,
}

#[derive(Debug, Serialize)]
pub struct View {
    #[serde(flatten)]
    mirror: Mirror,
    cycles: Cycles,
}

/// The daily closes of the chosen series of an instrument, by Paris day.
fn candle_days(conn: &Connection, isin: &str) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
    let Some(series) = series_of(conn, isin)? else {
        return Ok(BTreeMap::new());
    };
    let closes = repo::candle_closes(
        conn,
        &series.source,
        &series.symbol,
        Interval::D1.as_str(),
        i64::MIN,
    )?;
    Ok(closes
        .into_iter()
        .filter_map(|(ts, close)| Some((paris_day(ts)?, close)))
        .collect())
}

fn read(conn: &mut Connection, scope: &str) -> Result<Known, AppError> {
    let all = scope == ALL_ACCOUNTS;
    let mut entries = read_entries(conn)?;
    entries.retain(|entry| all || entry.account_kind == scope);
    let gifts = repo::gifts(conn)?;
    let mut candles: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    let mut lines = Vec::with_capacity(entries.len());
    for entry in &entries {
        if !candles.contains_key(&entry.isin) {
            candles.insert(entry.isin.clone(), candle_days(conn, &entry.isin)?);
        }
        lines.push(Line {
            account: entry.account_kind.clone(),
            isin: entry.isin.clone(),
            name: entry.name.clone(),
            holding: entry.holding.clone(),
            candles: candles[&entry.isin].clone(),
            gifts: gifts
                .iter()
                .filter(|(account, isin, _)| *account == entry.account_kind && *isin == entry.isin)
                .map(|(_, _, ts)| *ts)
                .collect(),
        });
    }
    let charges = repo::charges(conn)?
        .into_iter()
        .filter(|(account, _)| all || account == scope)
        .map(|(_, charge)| charge)
        .collect();
    Ok(Known {
        entries,
        lines,
        charges,
        withheld: repo::withheld(conn)?,
    })
}

fn build(known: &Known, prices: &PriceBoard, today: NaiveDate) -> Mirror {
    mirror::measure(mirror::Input {
        lines: &known.lines,
        charges: &known.charges,
        today,
        value_now: known.entries.iter().map(|entry| entry.value(prices)).sum(),
    })
}

/// The closed cycles of each instrument, account by account.
fn closed_cycles(known: &Known) -> Cycles {
    let taxes: Vec<Vec<(i64, f64)>> = known
        .lines
        .iter()
        .map(|line| {
            known
                .withheld
                .iter()
                .filter(|(account, isin, _, _)| *account == line.account && *isin == line.isin)
                .map(|(_, _, ts, tax)| (*ts, *tax))
                .collect()
        })
        .collect();
    let lines: Vec<cycles::Line> = known
        .lines
        .iter()
        .zip(&known.entries)
        .zip(&taxes)
        .map(|((line, entry), withheld)| cycles::Line {
            account: &line.account,
            isin: &line.isin,
            name: &line.name,
            movements: &line.holding.movements,
            gifts: &line.gifts,
            withheld,
            held: entry.qty,
        })
        .collect();
    cycles::measure(&lines)
}

#[tauri::command]
pub async fn mirror_get(state: State<'_, AppState>, scope: String) -> Result<View, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    mirror_at(&state.db, &state.prices, &scope, today).await
}

pub(crate) async fn mirror_at(
    db: &Db,
    prices: &PriceBoard,
    scope: &str,
    today: NaiveDate,
) -> Result<View, AppError> {
    if !SCOPES.contains(&scope) {
        return Err(AppError::Invalid(format!("unknown scope: {scope}")));
    }
    let wanted = scope.to_owned();
    let known = db.call(move |conn| read(conn, &wanted)).await?;
    Ok(View {
        mirror: build(&known, prices, today),
        cycles: closed_cycles(&known),
    })
}

/// The decisions by group and the passive reference, against one index quoted in euros.
#[derive(Debug, Serialize)]
pub struct Comparison {
    label: &'static str,
    groups: Vec<Group>,
    passive: Passive,
}

fn category(account: &str, kind: Option<&str>) -> &'static str {
    match (account, kind) {
        ("CRYPTO", _) => "Crypto",
        (_, Some("STOCK")) => "Actions",
        (_, Some("ETF")) => "Fonds",
        _ => "Autres",
    }
}

fn compared(
    conn: &Connection,
    known: &Known,
    prices: &PriceBoard,
    index: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
    now: i64,
) -> Result<(Vec<Group>, Passive), AppError> {
    let mut extra = Vec::with_capacity(known.entries.len());
    for entry in &known.entries {
        let kind = repo::instrument_get(conn, &entry.isin)?.map(|row| row.kind);
        let value = if entry.qty > 0.0 {
            entry.price(prices).map(|(price, _)| price * entry.qty)
        } else {
            Some(0.0)
        };
        extra.push((category(&entry.account_kind, kind.as_deref()), value));
    }
    let lines: Vec<compare::Line> = known
        .lines
        .iter()
        .zip(&extra)
        .map(|(line, (category, value))| compare::Line {
            account: &line.account,
            isin: &line.isin,
            category,
            movements: &line.holding.movements,
            gifts: &line.gifts,
            closes: &line.holding.closes,
            candles: &line.candles,
            value: *value,
        })
        .collect();
    Ok((
        compare::groups(&lines, index, today),
        compare::passive(&lines, index, now),
    ))
}

#[tauri::command]
pub async fn mirror_compare(
    state: State<'_, AppState>,
    scope: String,
    key: String,
) -> Result<Comparison, AppError> {
    if !SCOPES.contains(&scope.as_str()) {
        return Err(AppError::Invalid(format!("unknown scope: {scope}")));
    }
    let (_, label, symbol) = BENCHMARKS
        .iter()
        .find(|(name, _, _)| *name == key)
        .copied()
        .ok_or_else(|| AppError::Invalid(format!("unknown index: {key}")))?;
    // A failure is recorded by the request; an older cache can still answer.
    let refreshed = state
        .market
        .refresh(YAHOO, symbol, Interval::D1, false)
        .await;
    let candles = state.market.cached(YAHOO, symbol, Interval::D1).await?;
    if candles.is_empty() {
        return Err(refreshed.err().unwrap_or_else(|| {
            AppError::Invalid("Aucun cours n'a été trouvé pour cette référence.".into())
        }));
    }
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let now = Utc::now().timestamp();
    compare_at(
        &state.db,
        &state.prices,
        &scope,
        label,
        &candles,
        today,
        now,
    )
    .await
}

/// The comparison against the closes of `candles`, nothing asked of the network.
pub(crate) async fn compare_at(
    db: &Db,
    prices: &PriceBoard,
    scope: &str,
    label: &'static str,
    candles: &[Candle],
    today: NaiveDate,
    now: i64,
) -> Result<Comparison, AppError> {
    let index = daily_closes(candles);
    let (prices, scope) = (prices.clone(), scope.to_owned());
    let (groups, passive) = db
        .call(move |conn| {
            let known = read(conn, &scope)?;
            compared(conn, &known, &prices, &index, today, now)
        })
        .await?;
    Ok(Comparison {
        label,
        groups,
        passive,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::domain::classify::{Kind, FREE_RECEIPT};
    use crate::domain::perf::end_of_day;
    use crate::tr::export::Operation;

    const ISIN: &str = "FR0000120271";

    fn operation(id: &str, account: &str, ts: i64, tr_type: &str) -> Operation {
        Operation {
            id: id.to_owned(),
            account_id: account.to_owned(),
            ts,
            kind: Kind::Buy,
            tr_type: tr_type.to_owned(),
            isin: Some(ISIN.to_owned()),
            symbol: None,
            shares: Some(10.0),
            price: None,
            amount: 1000.0,
            fee: 1.0,
            tax: 0.0,
            raw: "{}".to_owned(),
        }
    }

    #[tokio::test]
    async fn reads_the_accounts_of_the_scope_and_knows_the_shares_received() {
        let db = Db::open_in_memory().unwrap();
        let bought = end_of_day(NaiveDate::from_ymd_opt(2026, 1, 12).unwrap()) - 3600;
        db.call(move |conn| {
            repo::account_upsert(conn, "PEA1", "PEA", "PEA")?;
            repo::account_upsert(conn, "CTO1", "CTO", "CTO")?;
            repo::instrument_seed(conn, ISIN, "TotalEnergies", "STOCK")?;
            repo::transactions_upsert(
                conn,
                &[
                    operation("1", "PEA1", bought, "BUY"),
                    operation("2", "CTO1", bought, FREE_RECEIPT),
                ],
            )
        })
        .await
        .unwrap();
        let all = db.call(|conn| read(conn, ALL_ACCOUNTS)).await.unwrap();
        assert_eq!(all.lines.len(), 2);
        assert_eq!(all.charges.len(), 2);
        let gifts: Vec<(&str, usize)> = all
            .lines
            .iter()
            .map(|line| (line.account.as_str(), line.gifts.len()))
            .collect();
        assert_eq!(gifts, [("CTO", 1), ("PEA", 0)]);
        let pea = db.call(|conn| read(conn, "PEA")).await.unwrap();
        assert_eq!((pea.lines.len(), pea.charges.len()), (1, 1));
    }
}
