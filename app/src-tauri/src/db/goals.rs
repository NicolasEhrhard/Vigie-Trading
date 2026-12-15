//! Goals, target allocations and funds added by the user (PLAN-6 § 3). Each write checks the
//! revision it was made from, so that a second window loses nothing.

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::domain::allocation::Target;
use crate::domain::goals::{Goal, Input, Origin, Revision, MAX_ACTIVE};
use crate::error::AppError;

const CONFLICT: &str = "Cette fiche a été modifiée ailleurs : rouvre-la avant d'enregistrer.";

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

fn revisions(conn: &Connection, goal: i64) -> Result<Vec<Revision>, AppError> {
    let mut statement = conn.prepare(
        "SELECT revision, created_at, from_day, monthly, low_bp, mid_bp, high_bp, inflation_bp,
                mid_origin, mid_period
         FROM goal_revisions WHERE goal_id = ?1 ORDER BY revision",
    )?;
    let rows = statement
        .query_map(params![goal], |row| {
            Ok(Revision {
                revision: row.get(0)?,
                created_at: row.get(1)?,
                from_day: day(row.get(2)?)?,
                monthly: row.get(3)?,
                low: pct(row.get(4)?),
                mid: pct(row.get(5)?),
                high: pct(row.get(6)?),
                inflation: pct(row.get(7)?),
                mid_origin: Origin::parse(&row.get::<_, String>(8)?),
                mid_period: row.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Every goal, the active ones first, oldest first.
pub fn list(conn: &Connection) -> Result<Vec<Goal>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, name, scope, target, target_day, state, created_at, start_day, start_value,
                start_invested
         FROM goals ORDER BY state = 'ARCHIVED', id",
    )?;
    let heads = statement
        .query_map([], |row| {
            Ok(Goal {
                id: row.get(0)?,
                name: row.get(1)?,
                scope: row.get(2)?,
                target: row.get(3)?,
                target_day: day(row.get(4)?)?,
                archived: row.get::<_, String>(5)? == "ARCHIVED",
                created_at: row.get(6)?,
                start_day: day(row.get(7)?)?,
                start_value: row.get(8)?,
                start_invested: row.get(9)?,
                revisions: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    heads
        .into_iter()
        .map(|mut goal| {
            goal.revisions = revisions(conn, goal.id)?;
            Ok(goal)
        })
        .collect()
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Goal>, AppError> {
    Ok(list(conn)?.into_iter().find(|goal| goal.id == id))
}

fn insert_revision(
    conn: &Connection,
    goal: i64,
    revision: u32,
    input: &Input,
    from_day: NaiveDate,
    now: i64,
) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO goal_revisions(goal_id, revision, created_at, from_day, monthly, low_bp,
           mid_bp, high_bp, inflation_bp, mid_origin, mid_period)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            goal,
            revision,
            now,
            from_day.to_string(),
            input.monthly,
            bp(input.low),
            bp(input.mid),
            bp(input.high),
            bp(input.inflation),
            input.mid_origin.as_str(),
            input.mid_period,
        ],
    )?;
    Ok(())
}

/// Where a new goal starts: the value and the money put in of its scope, today.
pub struct Start {
    pub day: NaiveDate,
    pub value: f64,
    pub invested: f64,
}

/// Creates a goal (`id` absent) or adds a revision from `base` (`id` given). The name, the target
/// and the date may change; a change of scope is refused: it would need another start.
pub fn save(
    conn: &mut Connection,
    id: Option<i64>,
    base: Option<u32>,
    input: &Input,
    start: Start,
    now: i64,
) -> Result<i64, AppError> {
    let tx = conn.transaction()?;
    let id = match id {
        None => {
            let active: i64 = tx.query_row(
                "SELECT count(*) FROM goals WHERE state = 'ACTIVE'",
                [],
                |row| row.get(0),
            )?;
            if active as usize >= MAX_ACTIVE {
                return Err(AppError::Invalid(format!(
                    "Au plus {MAX_ACTIVE} objectifs actifs."
                )));
            }
            tx.execute(
                "INSERT INTO goals(name, scope, target, target_day, state, created_at, start_day,
                   start_value, start_invested, revision)
                 VALUES(?1, ?2, ?3, ?4, 'ACTIVE', ?5, ?6, ?7, ?8, 1)",
                params![
                    input.name.trim(),
                    input.scope,
                    input.target,
                    input.target_day.to_string(),
                    now,
                    start.day.to_string(),
                    start.value,
                    start.invested,
                ],
            )?;
            let id = tx.last_insert_rowid();
            insert_revision(&tx, id, 1, input, start.day, now)?;
            id
        }
        Some(id) => {
            let found: Option<(u32, String)> = tx
                .query_row(
                    "SELECT revision, scope FROM goals WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((current, scope)) = found else {
                return Err(AppError::Invalid("Cet objectif n'existe plus.".into()));
            };
            if Some(current) != base {
                return Err(AppError::Invalid(CONFLICT.into()));
            }
            if scope != input.scope {
                return Err(AppError::Invalid(
                    "Le périmètre d'un objectif ne change pas : crée un nouvel objectif.".into(),
                ));
            }
            let next = current + 1;
            tx.execute(
                "UPDATE goals SET name = ?2, target = ?3, target_day = ?4, revision = ?5 WHERE id = ?1",
                params![id, input.name.trim(), input.target, input.target_day.to_string(), next],
            )?;
            insert_revision(&tx, id, next, input, start.day, now)?;
            id
        }
    };
    tx.commit()?;
    Ok(id)
}

pub fn archive(conn: &Connection, id: i64, archived: bool) -> Result<(), AppError> {
    let state = if archived { "ARCHIVED" } else { "ACTIVE" };
    conn.execute(
        "UPDATE goals SET state = ?2 WHERE id = ?1",
        params![id, state],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), AppError> {
    conn.execute("DELETE FROM goals WHERE id = ?1", params![id])?;
    Ok(())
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
    scope: &str,
    axis: &str,
) -> Result<Option<SavedTarget>, AppError> {
    let last: Option<(u32, i64)> = conn
        .query_row(
            "SELECT revision, max(created_at) FROM allocation_targets
             WHERE scope = ?1 AND axis = ?2 GROUP BY revision ORDER BY revision DESC LIMIT 1",
            params![scope, axis],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((revision, saved_at)) = last else {
        return Ok(None);
    };
    let mut statement = conn.prepare(
        "SELECT label, weight_bp FROM allocation_targets
         WHERE scope = ?1 AND axis = ?2 AND revision = ?3 ORDER BY weight_bp DESC, label",
    )?;
    let rows = statement
        .query_map(params![scope, axis, revision], |row| {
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
    scope: &str,
    axis: &str,
    rows: &[Target],
    base: Option<u32>,
    now: i64,
) -> Result<u32, AppError> {
    let tx = conn.transaction()?;
    let current: Option<u32> = tx
        .query_row(
            "SELECT max(revision) FROM allocation_targets WHERE scope = ?1 AND axis = ?2",
            params![scope, axis],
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
            "INSERT INTO allocation_targets(scope, axis, revision, label, weight_bp, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![scope, axis, next, row.label.trim(), bp(row.pct), now],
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
    use crate::domain::goals::Origin;

    fn input(monthly: f64) -> Input {
        Input {
            name: "Apport".into(),
            scope: "ALL".into(),
            target: 100_000.0,
            target_day: "2034-12-15".parse().unwrap(),
            monthly,
            low: 2.0,
            mid: 5.0,
            high: 8.0,
            inflation: 2.0,
            mid_origin: Origin::Manual,
            mid_period: None,
        }
    }

    fn start(day: &str) -> Start {
        Start {
            day: day.parse().unwrap(),
            value: 20_000.0,
            invested: 18_000.0,
        }
    }

    #[tokio::test]
    async fn revisions_pile_up_and_a_stale_window_is_refused() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let id = save(conn, None, None, &input(250.0), start("2024-12-15"), 1)?;
            save(
                conn,
                Some(id),
                Some(1),
                &input(300.0),
                start("2025-06-15"),
                2,
            )?;
            // A second window still on revision 1.
            assert!(save(
                conn,
                Some(id),
                Some(1),
                &input(400.0),
                start("2025-07-01"),
                3
            )
            .is_err());
            let goal = get(conn, id)?.unwrap();
            assert_eq!(goal.revisions.len(), 2);
            assert_eq!(goal.revisions[0].monthly, 250.0);
            assert_eq!(goal.revisions[1].from_day.to_string(), "2025-06-15");
            // The start is that of the creation.
            assert_eq!(goal.start_day.to_string(), "2024-12-15");
            let other = Input {
                scope: "PEA".into(),
                ..input(300.0)
            };
            assert!(save(conn, Some(id), Some(2), &other, start("2025-08-01"), 4).is_err());
            archive(conn, id, true)?;
            assert!(get(conn, id)?.unwrap().archived);
            delete(conn, id)?;
            let left: i64 =
                conn.query_row("SELECT count(*) FROM goal_revisions", [], |row| row.get(0))?;
            assert_eq!(left, 0);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_database_refuses_unordered_rates() {
        let db = Db::open_in_memory().unwrap();
        let result = db
            .call(|conn| {
                let unordered = Input {
                    low: 9.0,
                    ..input(0.0)
                };
                save(conn, None, None, &unordered, start("2024-12-15"), 1)
            })
            .await;
        assert!(result.is_err());
        let left = db
            .call(|conn| {
                Ok(conn.query_row("SELECT count(*) FROM goals", [], |row| row.get::<_, i64>(0))?)
            })
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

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
            assert_eq!(target_save(conn, "ALL", "kind", &rows, None, 5)?, 1);
            let bad = vec![Target {
                label: "ETF".into(),
                pct: 90.0,
            }];
            assert!(target_save(conn, "ALL", "kind", &bad, Some(1), 6).is_err());
            assert!(target_save(conn, "ALL", "kind", &rows, None, 6).is_err());
            let saved = target_get(conn, "ALL", "kind")?.unwrap();
            assert_eq!(saved.revision, 1);
            assert_eq!(saved.rows[0].label, "ETF");
            assert!(target_get(conn, "PEA", "kind")?.is_none());
            Ok(())
        })
        .await
        .unwrap();
    }
}
