//! Reading and writing of the observations of PLAN-5 § 3.1. Rows are only ever added;
//! they are erased by the user alone, instrument by instrument.

use chrono::NaiveDate;
use rusqlite::{params, Connection};

use crate::db::repo;
use crate::domain::dossier::{Guidance, Metric};
use crate::domain::expectations::{self, Basis, Estimate, Origin, PeriodKind, Reported, Stamp};
use crate::error::AppError;

/// The setting that lets the answers received be kept (off until the user turns it on).
pub const ARCHIVE_SETTING: &str = "expectations.archive";

pub fn archive_enabled(conn: &Connection) -> Result<bool, AppError> {
    Ok(repo::setting_get(conn, ARCHIVE_SETTING)?.as_deref() == Some("1"))
}

fn day(text: Option<String>) -> Option<NaiveDate> {
    text.and_then(|text| text.parse().ok())
}

fn written(day: Option<NaiveDate>) -> Option<String> {
    day.map(|day| day.to_string())
}

/// Adds an observation unless it says nothing new. A figure received is compared with the
/// last one known at that time, so that A, B then A are all kept; a figure read from a
/// file is only compared with the same declared moment.
pub fn estimate_record(conn: &Connection, isin: &str, line: &Estimate) -> Result<bool, AppError> {
    let hash = line.hash();
    let known = if line.origin == Origin::Feed {
        let last: Option<String> = conn
            .query_row(
                "SELECT hash FROM estimate_observations
                 WHERE isin = ?1 AND source = ?2 AND symbol = ?3 AND period_end = ?4
                   AND origin = 'FEED' AND observed_at <= ?5
                 ORDER BY observed_at DESC, id DESC LIMIT 1",
                params![
                    isin,
                    line.source,
                    line.symbol,
                    line.period_end.to_string(),
                    line.stamp.observed_at
                ],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(none_if_no_row)?;
        last.as_deref() == Some(hash.as_str())
    } else {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM estimate_observations
             WHERE isin = ?1 AND source = ?2 AND symbol = ?3 AND period_end = ?4
               AND declared_at IS ?5 AND declared_day IS ?6 AND hash = ?7)",
            params![
                isin,
                line.source,
                line.symbol,
                line.period_end.to_string(),
                line.stamp.declared_at,
                written(line.stamp.declared_day),
                hash
            ],
            |row| row.get(0),
        )?
    };
    if known {
        return Ok(false);
    }
    let added = conn.execute(
        "INSERT OR IGNORE INTO estimate_observations(isin, source, symbol, period_end,
            period_kind, event_day, date_is_estimate, observed_at, declared_at, declared_day,
            published_at, currency, basis, eps, revenue, origin, hash)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            isin,
            line.source,
            line.symbol,
            line.period_end.to_string(),
            line.period_kind.as_str(),
            written(line.event_day),
            line.date_is_estimate,
            line.stamp.observed_at,
            line.stamp.declared_at,
            written(line.stamp.declared_day),
            line.published_at,
            line.currency,
            line.basis.as_str(),
            line.eps,
            line.revenue,
            line.origin.as_str(),
            hash
        ],
    )?;
    Ok(added > 0)
}

fn none_if_no_row<T>(error: rusqlite::Error) -> Result<Option<T>, rusqlite::Error> {
    match error {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(other),
    }
}

/// As `estimate_record`, for a published figure: a restatement adds a line.
pub fn reported_record(conn: &Connection, isin: &str, line: &Reported) -> Result<bool, AppError> {
    let hash = line.hash();
    let known = if line.origin == Origin::Feed {
        let last: Option<String> = conn
            .query_row(
                "SELECT hash FROM reported_observations
                 WHERE isin = ?1 AND source = ?2 AND symbol = ?3 AND period_end = ?4
                   AND origin = 'FEED' AND observed_at <= ?5
                 ORDER BY observed_at DESC, id DESC LIMIT 1",
                params![
                    isin,
                    line.source,
                    line.symbol,
                    line.period_end.to_string(),
                    line.stamp.observed_at
                ],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(none_if_no_row)?;
        last.as_deref() == Some(hash.as_str())
    } else {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM reported_observations
             WHERE isin = ?1 AND source = ?2 AND symbol = ?3 AND period_end = ?4
               AND declared_at IS ?5 AND declared_day IS ?6 AND hash = ?7)",
            params![
                isin,
                line.source,
                line.symbol,
                line.period_end.to_string(),
                line.stamp.declared_at,
                written(line.stamp.declared_day),
                hash
            ],
            |row| row.get(0),
        )?
    };
    if known {
        return Ok(false);
    }
    let added = conn.execute(
        "INSERT OR IGNORE INTO reported_observations(isin, source, symbol, period_end,
            period_kind, effective_day, observed_at, declared_at, declared_day, published_at,
            currency, basis, eps, revenue, eps_estimate_history, revenue_estimate_history,
            gross_margin, operating_margin, free_cash_flow, url, origin, hash)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22)",
        params![
            isin,
            line.source,
            line.symbol,
            line.period_end.to_string(),
            line.period_kind.as_str(),
            written(line.effective_day),
            line.stamp.observed_at,
            line.stamp.declared_at,
            written(line.stamp.declared_day),
            line.published_at,
            line.currency,
            line.basis.as_str(),
            line.eps,
            line.revenue,
            line.eps_estimate_history,
            line.revenue_estimate_history,
            line.gross_margin,
            line.operating_margin,
            line.free_cash_flow,
            line.url,
            line.origin.as_str(),
            hash
        ],
    )?;
    Ok(added > 0)
}

fn stamp(row: &rusqlite::Row<'_>) -> rusqlite::Result<Stamp> {
    Ok(Stamp {
        observed_at: row.get("observed_at")?,
        declared_at: row.get("declared_at")?,
        declared_day: day(row.get("declared_day")?),
    })
}

fn kind(row: &rusqlite::Row<'_>) -> rusqlite::Result<PeriodKind> {
    Ok(PeriodKind::parse(&row.get::<_, String>("period_kind")?).unwrap_or_default())
}

fn basis(row: &rusqlite::Row<'_>) -> rusqlite::Result<Basis> {
    Ok(Basis::parse(&row.get::<_, String>("basis")?).unwrap_or_default())
}

/// Every estimate kept of an instrument, oldest first.
pub fn estimates(conn: &Connection, isin: &str) -> Result<Vec<Estimate>, AppError> {
    let mut statement = conn.prepare(
        "SELECT * FROM estimate_observations WHERE isin = ?1
         ORDER BY period_end, observed_at, id",
    )?;
    let rows = statement
        .query_map(params![isin], |row| {
            Ok((
                day(row.get("period_end")?),
                Estimate {
                    source: row.get("source")?,
                    symbol: row.get("symbol")?,
                    period_end: NaiveDate::default(),
                    period_kind: kind(row)?,
                    event_day: day(row.get("event_day")?),
                    date_is_estimate: row.get("date_is_estimate")?,
                    stamp: stamp(row)?,
                    published_at: row.get("published_at")?,
                    currency: row.get("currency")?,
                    basis: basis(row)?,
                    eps: row.get("eps")?,
                    revenue: row.get("revenue")?,
                    origin: Origin::parse(&row.get::<_, String>("origin")?),
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(end, line)| end.map(|period_end| Estimate { period_end, ..line }))
        .collect())
}

/// Every published figure kept of an instrument, oldest first.
pub fn reported(conn: &Connection, isin: &str) -> Result<Vec<Reported>, AppError> {
    let mut statement = conn.prepare(
        "SELECT * FROM reported_observations WHERE isin = ?1
         ORDER BY period_end, observed_at, id",
    )?;
    let rows = statement
        .query_map(params![isin], |row| {
            Ok((
                day(row.get("period_end")?),
                Reported {
                    source: row.get("source")?,
                    symbol: row.get("symbol")?,
                    period_end: NaiveDate::default(),
                    period_kind: kind(row)?,
                    effective_day: day(row.get("effective_day")?),
                    stamp: stamp(row)?,
                    published_at: row.get("published_at")?,
                    currency: row.get("currency")?,
                    basis: basis(row)?,
                    eps: row.get("eps")?,
                    revenue: row.get("revenue")?,
                    eps_estimate_history: row.get("eps_estimate_history")?,
                    revenue_estimate_history: row.get("revenue_estimate_history")?,
                    gross_margin: row.get("gross_margin")?,
                    operating_margin: row.get("operating_margin")?,
                    free_cash_flow: row.get("free_cash_flow")?,
                    url: row.get("url")?,
                    origin: Origin::parse(&row.get::<_, String>("origin")?),
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(end, line)| end.map(|period_end| Reported { period_end, ..line }))
        .collect())
}

/// Keeps what an answer received at `now` tells; the number of lines added.
pub fn archive_answer(
    conn: &Connection,
    isin: &str,
    symbol: &str,
    json: &str,
    now: i64,
) -> Result<u32, AppError> {
    let (estimates, reported) = expectations::from_answer(isin, symbol, json, now);
    let mut added = 0;
    for line in &estimates {
        added += u32::from(estimate_record(conn, isin, line)?);
    }
    for line in &reported {
        added += u32::from(reported_record(conn, isin, line)?);
    }
    Ok(added)
}

/// Keeps what is already in the cache, dated with the day it was received. A symbol shared
/// by several instruments is left out. Returns `(added, left out)`; running it again adds
/// nothing.
pub fn archive_cache(conn: &mut Connection) -> Result<(u32, u32), AppError> {
    let tx = conn.transaction()?;
    let documents = {
        let mut statement = tx.prepare(
            "SELECT symbol, json, fetched_at FROM market_documents
             WHERE source = 'YAHOO' AND topic = 'earnings' ORDER BY fetched_at",
        )?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    let (mut added, mut left_out) = (0, 0);
    for (symbol, json, fetched_at) in documents {
        let isins = {
            let mut statement = tx.prepare(
                "SELECT DISTINCT isin FROM chart_sources WHERE source = 'YAHOO' AND symbol = ?1",
            )?;
            let rows = statement
                .query_map(params![symbol], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        match isins.as_slice() {
            [isin] => added += archive_answer(&tx, isin, &symbol, &json, fetched_at)?,
            _ => left_out += 1,
        }
    }
    tx.commit()?;
    Ok((added, left_out))
}

/// Adds the outlook a company gave.
pub fn guidance_add(
    conn: &Connection,
    isin: &str,
    given: &Guidance,
    now: i64,
) -> Result<(), AppError> {
    let metric = match given.metric {
        Metric::Eps => "eps",
        Metric::Revenue => "revenue",
        Metric::GrossMargin => "gross_margin",
        Metric::OperatingMargin => "operating_margin",
    };
    conn.execute(
        "INSERT INTO guidance_observations(isin, period_end, period_kind, metric, low, high,
            currency, basis, published_day, observed_at, url, origin)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'MANUAL')",
        params![
            isin,
            given.period_end.to_string(),
            given.period_kind.as_str(),
            metric,
            given.low,
            given.high,
            given.currency,
            given.basis.as_str(),
            given.published_day.to_string(),
            now,
            given.url
        ],
    )?;
    Ok(())
}

pub fn guidance(conn: &Connection, isin: &str) -> Result<Vec<Guidance>, AppError> {
    let mut statement = conn.prepare(
        "SELECT * FROM guidance_observations WHERE isin = ?1
         ORDER BY period_end DESC, published_day DESC, id DESC",
    )?;
    let rows = statement
        .query_map(params![isin], |row| {
            let metric: String = row.get("metric")?;
            Ok((
                day(row.get("period_end")?),
                day(row.get("published_day")?),
                Metric::parse(&metric),
                (
                    row.get::<_, i64>("id")?,
                    kind(row)?,
                    row.get::<_, f64>("low")?,
                    row.get::<_, f64>("high")?,
                    row.get::<_, Option<String>>("currency")?,
                    basis(row)?,
                    row.get::<_, Option<String>>("url")?,
                ),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(end, published, metric, rest)| {
            let (id, period_kind, low, high, currency, basis, url) = rest;
            Some(Guidance {
                id,
                period_end: end?,
                period_kind,
                metric: metric?,
                low,
                high,
                currency,
                basis,
                published_day: published?,
                url,
            })
        })
        .collect())
}

pub fn guidance_remove(conn: &Connection, id: i64) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM guidance_observations WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

/// Records the last try of a source.
pub fn source_status_set(
    conn: &Connection,
    source: &str,
    dataset: &str,
    now: i64,
    code: &str,
) -> Result<(), AppError> {
    let success = matches!(code, "OK" | "EMPTY").then_some(now);
    conn.execute(
        "INSERT INTO source_status(source, dataset, last_try, last_success, code)
         VALUES(?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(source, dataset) DO UPDATE SET last_try = excluded.last_try,
           last_success = COALESCE(excluded.last_success, last_success), code = excluded.code",
        params![source, dataset, now, success, code],
    )?;
    Ok(())
}

/// Erases everything kept about the results of an instrument, at once.
pub fn delete_dossier(conn: &mut Connection, isin: &str) -> Result<usize, AppError> {
    let tx = conn.transaction()?;
    let mut erased = 0;
    for table in [
        "estimate_observations",
        "reported_observations",
        "guidance_observations",
    ] {
        erased += tx.execute(
            &format!("DELETE FROM {table} WHERE isin = ?1"),
            params![isin],
        )?;
    }
    tx.commit()?;
    Ok(erased)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::SourceRow;
    use crate::db::Db;

    const ISIN: &str = "US0000000002";
    const BEFORE: &str = include_str!("../../../docs/exemples/attentes-reponse-1.json");
    const AFTER: &str = include_str!("../../../docs/exemples/attentes-reponse-2.json");

    fn at(text: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(text)
            .unwrap()
            .timestamp()
    }

    #[tokio::test]
    async fn keeps_what_was_expected_after_the_quarter_changes_and_a_restart() {
        let path = std::env::temp_dir().join(format!("vigie-attentes-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        db.call(|conn| {
            let before = at("2026-10-20T12:00:00Z");
            assert_eq!(archive_answer(conn, ISIN, "DEMO", BEFORE, before)?, 2);
            // The same answer again adds nothing.
            assert_eq!(archive_answer(conn, ISIN, "DEMO", BEFORE, before + 60)?, 0);
            assert_eq!(
                archive_answer(conn, ISIN, "DEMO", AFTER, at("2026-10-23T12:00:00Z"))?,
                2
            );
            Ok(())
        })
        .await
        .unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        let (expected, published) = db
            .call(|conn| Ok((estimates(conn, ISIN)?, reported(conn, ISIN)?)))
            .await
            .unwrap();
        let third = expected
            .iter()
            .find(|line| line.period_end.to_string() == "2026-09-30")
            .unwrap();
        assert_eq!(third.revenue, Some(1e9));
        assert_eq!(third.stamp.observed_at, at("2026-10-20T12:00:00Z"));
        assert!(published.iter().any(|line| line.eps == Some(1.32)));
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn keeps_a_change_and_the_return_to_the_first_figure() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let other = BEFORE.replace("\"raw\":1000000000", "\"raw\":1050000000");
            let from = at("2026-10-01T12:00:00Z");
            for (step, json) in [BEFORE, other.as_str(), BEFORE, BEFORE].iter().enumerate() {
                archive_answer(conn, ISIN, "DEMO", json, from + step as i64 * 86_400)?;
            }
            let revenues: Vec<f64> = estimates(conn, ISIN)?
                .iter()
                .filter_map(|line| line.revenue)
                .collect();
            assert_eq!(revenues, [1e9, 1.05e9, 1e9]);
            assert_eq!(delete_dossier(conn, ISIN)?, 4);
            assert!(estimates(conn, ISIN)?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn reads_the_cache_once_and_leaves_out_a_shared_symbol() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let source = |symbol: &str| SourceRow {
                source: "YAHOO".into(),
                symbol: symbol.into(),
                exch_code: None,
                label: symbol.into(),
                currency: None,
                rank: 0,
            };
            for (isin, symbol) in [
                (ISIN, "DEMO"),
                ("US0000000003", "TWIN"),
                ("US0000000004", "TWIN"),
            ] {
                repo::instrument_seed(conn, isin, isin, "STOCK")?;
                repo::sources_replace(conn, isin, &[source(symbol)])?;
            }
            let seen = at("2026-10-20T12:00:00Z");
            repo::market_document_save(conn, "YAHOO", "DEMO", "earnings", BEFORE, seen)?;
            repo::market_document_save(conn, "YAHOO", "TWIN", "earnings", BEFORE, seen)?;
            assert_eq!(archive_cache(conn)?, (2, 1));
            assert_eq!(archive_cache(conn)?, (0, 1));
            // Dated with the day it was received, not the day it is read.
            assert_eq!(estimates(conn, ISIN)?[0].stamp.observed_at, seen);
            assert!(!archive_enabled(conn)?);
            Ok(())
        })
        .await
        .unwrap();
    }
}
