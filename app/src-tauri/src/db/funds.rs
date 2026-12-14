//! Imported compositions of funds. Each import is kept with its date and its hash: a
//! corrected file is a new snapshot.

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::domain::stress::{Composition, Exposure, Nature, Part};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: i64,
    pub fund_isin: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    pub imported_at: i64,
    pub exposure: String,
    pub coverage: f64,
    pub lines: i64,
}

fn exposure_of(text: &str) -> Exposure {
    match text {
        "PHYSICAL" => Exposure::Physical,
        "INDEX" => Exposure::Index,
        _ => Exposure::Collateral,
    }
}

fn nature_of(text: &str) -> Nature {
    match text {
        "EQUITY" => Nature::Equity,
        "BOND" => Nature::Bond,
        "CASH" => Nature::Cash,
        "DERIVATIVE" => Nature::Derivative,
        "FUND" => Nature::Fund,
        _ => Nature::Other,
    }
}

/// Writes a composition; `false` when the very same is already there.
pub fn save(
    conn: &mut Connection,
    fund_isin: &str,
    composition: &Composition,
    now: i64,
) -> Result<bool, AppError> {
    let mut digest = Sha256::new();
    let as_of = composition.as_of.map(|day| day.to_string());
    digest.update(format!("{as_of:?}|{}", composition.exposure.as_str()));
    for part in &composition.parts {
        digest.update(format!("{part:?}\u{1f}"));
    }
    let hash: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let tx = conn.transaction()?;
    let added = tx.execute(
        "INSERT OR IGNORE INTO fund_snapshots(fund_isin, source, as_of, imported_at, hash,
            exposure_kind, coverage)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            fund_isin,
            composition.source,
            as_of,
            now,
            hash,
            composition.exposure.as_str(),
            composition.coverage().min(1.001)
        ],
    )?;
    if added == 0 {
        return Ok(false);
    }
    let snapshot = tx.last_insert_rowid();
    for (line, part) in composition.parts.iter().enumerate() {
        tx.execute(
            "INSERT INTO fund_components(snapshot_id, line, isin, issuer_id, name, weight,
                nature, sector, match_state)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                snapshot,
                line as i64,
                part.isin,
                part.issuer,
                part.name,
                part.weight,
                part.nature.as_str(),
                part.sector,
                if part.isin.is_some() { "ISIN" } else { "NONE" }
            ],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

/// The composition in force at `day`: the latest dated at or before it, else the latest
/// without a date.
pub fn at(
    conn: &Connection,
    fund_isin: &str,
    day: NaiveDate,
) -> Result<Option<Composition>, AppError> {
    let found: Option<(i64, String, Option<String>, String)> = conn
        .query_row(
            "SELECT id, source, as_of, exposure_kind FROM fund_snapshots
             WHERE fund_isin = ?1 AND (as_of IS NULL OR as_of <= ?2)
             ORDER BY as_of IS NULL, as_of DESC, imported_at DESC, id DESC LIMIT 1",
            params![fund_isin, day.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((id, source, as_of, exposure)) = found else {
        return Ok(None);
    };
    let mut statement = conn.prepare(
        "SELECT isin, issuer_id, name, weight, nature, sector FROM fund_components
         WHERE snapshot_id = ?1 ORDER BY line",
    )?;
    let parts = statement
        .query_map(params![id], |row| {
            Ok(Part {
                isin: row.get(0)?,
                issuer: row.get(1)?,
                name: row.get(2)?,
                weight: row.get(3)?,
                nature: nature_of(&row.get::<_, String>(4)?),
                sector: row.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(Composition {
        source,
        as_of: as_of.and_then(|day| day.parse().ok()),
        exposure: exposure_of(&exposure),
        parts,
    }))
}

pub fn list(conn: &Connection) -> Result<Vec<Snapshot>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, fund_isin, source, as_of, imported_at, exposure_kind, coverage,
                (SELECT COUNT(*) FROM fund_components WHERE snapshot_id = fund_snapshots.id)
         FROM fund_snapshots ORDER BY fund_isin, imported_at DESC, id DESC",
    )?;
    let found = statement
        .query_map([], |row| {
            Ok(Snapshot {
                id: row.get(0)?,
                fund_isin: row.get(1)?,
                source: row.get(2)?,
                as_of: row.get(3)?,
                imported_at: row.get(4)?,
                exposure: row.get(5)?,
                coverage: row.get(6)?,
                lines: row.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

pub fn delete(conn: &Connection, id: i64) -> Result<usize, AppError> {
    conn.execute(
        "DELETE FROM fund_components WHERE snapshot_id = ?1",
        params![id],
    )?;
    Ok(conn.execute("DELETE FROM fund_snapshots WHERE id = ?1", params![id])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn composition(as_of: Option<&str>, weight: f64) -> Composition {
        Composition {
            source: "test".into(),
            as_of: as_of.map(|day| day.parse().unwrap()),
            exposure: Exposure::Physical,
            parts: vec![Part {
                isin: Some("US0000000002".into()),
                issuer: None,
                name: "Demo".into(),
                weight,
                nature: Nature::Equity,
                sector: None,
            }],
        }
    }

    #[tokio::test]
    async fn gives_the_composition_in_force_and_keeps_one_of_each() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let day = |text: &str| text.parse::<NaiveDate>().unwrap();
            assert!(save(conn, "F", &composition(None, 0.1), 1)?);
            assert_eq!(at(conn, "F", day("2026-12-14"))?.unwrap().as_of, None);
            assert!(save(conn, "F", &composition(Some("2026-06-30"), 0.2), 2)?);
            assert!(save(conn, "F", &composition(Some("2026-09-30"), 0.3), 3)?);
            assert!(!save(conn, "F", &composition(Some("2026-09-30"), 0.3), 4)?);
            let held = at(conn, "F", day("2026-08-01"))?.unwrap();
            assert!((held.parts[0].weight - 0.2).abs() < 1e-12);
            assert_eq!(list(conn)?.len(), 3);
            for snapshot in list(conn)? {
                delete(conn, snapshot.id)?;
            }
            assert!(at(conn, "F", day("2026-12-14"))?.is_none());
            Ok(())
        })
        .await
        .unwrap();
    }
}
