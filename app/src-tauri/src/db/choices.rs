//! Choices of the user kept in the database (PLAN-6 § 3): target allocations and funds added to
//! the catalogue. Each write of a target checks the revision it was made from.

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::domain::allocation::Target;
use crate::error::AppError;

const CONFLICT: &str = "Cette cible a été modifiée ailleurs : rouvre-la avant d'enregistrer.";

fn bp(pct: f64) -> i64 {
    (pct * 100.0).round() as i64
}

fn pct(bp: i64) -> f64 {
    bp as f64 / 100.0
}

fn day(text: String) -> rusqlite::Result<NaiveDate> {
    text.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

// ---- Target allocations ----

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTarget {
    pub revision: u32,
    pub saved_at: i64,
    pub rows: Vec<Target>,
}

pub fn target_get(
    conn: &Connection,
    connection: &str,
    scope: &str,
    axis: &str,
) -> Result<Option<SavedTarget>, AppError> {
    let last: Option<(u32, i64)> = conn
        .query_row(
            "SELECT revision, max(created_at) FROM allocation_targets
             WHERE connection_id = ?3 AND scope = ?1 AND axis = ?2 GROUP BY revision ORDER BY revision DESC LIMIT 1",
            params![scope, axis, connection],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((revision, saved_at)) = last else {
        return Ok(None);
    };
    let mut statement = conn.prepare(
        "SELECT label, weight_bp FROM allocation_targets
         WHERE connection_id = ?4 AND scope = ?1 AND axis = ?2 AND revision = ?3 ORDER BY weight_bp DESC, label",
    )?;
    let rows = statement
        .query_map(params![scope, axis, revision, connection], |row| {
            Ok(Target {
                label: row.get(0)?,
                pct: pct(row.get(1)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(SavedTarget {
        revision,
        saved_at,
        rows,
    }))
}

/// Saves a new revision; the weights, once rounded to basis points, must sum to 10 000.
pub fn target_save(
    conn: &mut Connection,
    connection: &str,
    scope: &str,
    axis: &str,
    rows: &[Target],
    base: Option<u32>,
    now: i64,
) -> Result<u32, AppError> {
    let tx = conn.transaction()?;
    let current: Option<u32> = tx
        .query_row(
            "SELECT max(revision) FROM allocation_targets
             WHERE connection_id = ?3 AND scope = ?1 AND axis = ?2",
            params![scope, axis, connection],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    if current != base {
        return Err(AppError::Invalid(CONFLICT.into()));
    }
    let next = current.unwrap_or(0) + 1;
    let sum: i64 = rows.iter().map(|row| bp(row.pct)).sum();
    if sum != 10_000 {
        return Err(AppError::Invalid(
            "La somme de la cible doit faire 100 %.".into(),
        ));
    }
    for row in rows {
        tx.execute(
            "INSERT INTO allocation_targets(scope, axis, revision, label, weight_bp, created_at,
                                            connection_id)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                scope,
                axis,
                next,
                row.label.trim(),
                bp(row.pct),
                now,
                connection
            ],
        )?;
    }
    tx.commit()?;
    Ok(next)
}

// ---- Funds added by the user ----

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserFund {
    #[serde(default)]
    pub id: i64,
    pub isin: String,
    pub other_isin: String,
    pub name: String,
    pub ter: f64,
    pub as_of: Option<NaiveDate>,
    pub note: Option<String>,
}

pub fn user_funds(conn: &Connection, isin: &str) -> Result<Vec<UserFund>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, isin, other_isin, name, ter, as_of, note FROM fund_equivalents_user
         WHERE isin = ?1 ORDER BY name",
    )?;
    let rows = statement
        .query_map(params![isin], |row| {
            Ok(UserFund {
                id: row.get(0)?,
                isin: row.get(1)?,
                other_isin: row.get(2)?,
                name: row.get(3)?,
                ter: row.get(4)?,
                as_of: row.get::<_, Option<String>>(5)?.map(day).transpose()?,
                note: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn user_fund_save(conn: &Connection, fund: &UserFund, now: i64) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO fund_equivalents_user(isin, other_isin, name, ter, as_of, note, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(isin, other_isin) DO UPDATE SET name = excluded.name, ter = excluded.ter,
           as_of = excluded.as_of, note = excluded.note",
        params![
            fund.isin,
            fund.other_isin.trim().to_uppercase(),
            fund.name.trim(),
            fund.ter,
            fund.as_of.map(|day| day.to_string()),
            fund.note,
            now
        ],
    )?;
    Ok(())
}

pub fn user_fund_delete(conn: &Connection, id: i64) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM fund_equivalents_user WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn targets_are_versioned_and_must_sum_to_one_hundred() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let rows = vec![
                Target {
                    label: "ETF".into(),
                    pct: 70.0,
                },
                Target {
                    label: "Actions".into(),
                    pct: 20.0,
                },
                Target {
                    label: "Crypto".into(),
                    pct: 10.0,
                },
            ];
            assert_eq!(target_save(conn, "tr", "ALL", "kind", &rows, None, 5)?, 1);
            let bad = vec![Target {
                label: "ETF".into(),
                pct: 90.0,
            }];
            assert!(target_save(conn, "tr", "ALL", "kind", &bad, Some(1), 6).is_err());
            assert!(target_save(conn, "tr", "ALL", "kind", &rows, None, 6).is_err());
            let saved = target_get(conn, "tr", "ALL", "kind")?.unwrap();
            assert_eq!(saved.revision, 1);
            assert_eq!(saved.rows[0].label, "ETF");
            assert!(target_get(conn, "tr", "PEA", "kind")?.is_none());
            // Another connection has targets of its own.
            assert!(target_get(conn, "xtb", "ALL", "kind")?.is_none());
            assert_eq!(target_save(conn, "xtb", "ALL", "kind", &rows, None, 8)?, 1);
            assert_eq!(target_get(conn, "tr", "ALL", "kind")?.unwrap().saved_at, 5);
            Ok(())
        })
        .await
        .unwrap();
    }
}
