//! What the margin page keeps (PLAN-17 § 3): the limits and the plan of defence of each account,
//! and what the broker asks for each market.

use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::margin::{Band, Limits};
use crate::domain::trial::{move_allowed, Crisis, Family, CRISES};
use crate::error::AppError;

/// A limit, as its line names it.
fn slot<'a>(limits: &'a mut Limits, kind: &str) -> Option<&'a mut Option<f64>> {
    match kind {
        "MARGIN" => Some(&mut limits.margin),
        "ALL_STOPS" => Some(&mut limits.all_stops),
        "ONE_STOP" => Some(&mut limits.one_stop),
        "MOVEMENT" => Some(&mut limits.movement),
        _ => None,
    }
}

pub fn limits_of(conn: &Connection, account_id: &str) -> Result<Limits, AppError> {
    let mut statement = conn.prepare("SELECT kind, value FROM lev_limits WHERE account_id = ?1")?;
    let rows = statement
        .query_map([account_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut limits = Limits::default();
    for (kind, value) in rows {
        if let Some(slot) = slot(&mut limits, &kind) {
            *slot = Some(value);
        }
    }
    Ok(limits)
}

/// Sets a limit, or removes it with `None`.
pub fn set_limit(
    conn: &Connection,
    account_id: &str,
    kind: &str,
    value: Option<f64>,
) -> Result<(), AppError> {
    let allowed = value.is_none_or(|value| value > 0.0 && value <= 100.0);
    if !allowed || slot(&mut Limits::default(), kind).is_none() {
        return Err(AppError::Invalid("limite impossible".into()));
    }
    match value {
        Some(value) => conn.execute(
            "INSERT INTO lev_limits(account_id, kind, value) VALUES(?1, ?2, ?3)
             ON CONFLICT(account_id, kind) DO UPDATE SET value = ?3",
            params![account_id, kind, value],
        )?,
        None => conn.execute(
            "DELETE FROM lev_limits WHERE account_id = ?1 AND kind = ?2",
            params![account_id, kind],
        )?,
    };
    Ok(())
}

/// What the person wrote for a tier; an empty text when nothing.
pub fn defence_of(conn: &Connection, account_id: &str, tier: i64) -> Result<String, AppError> {
    Ok(conn
        .query_row(
            "SELECT text FROM lev_defence WHERE account_id = ?1 AND tier = ?2",
            params![account_id, tier],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_default())
}

pub fn set_defence(
    conn: &Connection,
    account_id: &str,
    tier: i64,
    text: &str,
) -> Result<(), AppError> {
    let text = text.trim();
    if text.is_empty() {
        conn.execute(
            "DELETE FROM lev_defence WHERE account_id = ?1 AND tier = ?2",
            params![account_id, tier],
        )?;
    } else {
        conn.execute(
            "INSERT INTO lev_defence(account_id, tier, text) VALUES(?1, ?2, ?3)
             ON CONFLICT(account_id, tier) DO UPDATE SET text = ?3",
            params![account_id, tier, text],
        )?;
    }
    Ok(())
}

/// What the broker asks for a market.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rules {
    pub bands: Vec<Band>,
    pub min_size: Option<f64>,
    pub contract_size: Option<f64>,
    pub currency: Option<String>,
}

pub fn write_rules(conn: &Connection, epic: &str, rules: &Rules, now: i64) -> Result<(), AppError> {
    let bands: Vec<(f64, Option<f64>, f64)> = rules
        .bands
        .iter()
        .map(|band| (band.min, band.max, band.rate))
        .collect();
    let bands = serde_json::to_string(&bands)
        .map_err(|error| AppError::Invalid(format!("market rules: {error}")))?;
    conn.execute(
        "INSERT INTO lev_market_rules(epic, bands, min_size, read_at, contract_size, currency)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(epic) DO UPDATE SET bands = ?2, min_size = ?3, read_at = ?4,
           contract_size = ?5, currency = ?6",
        params![
            epic,
            bands,
            rules.min_size,
            now,
            rules.contract_size,
            rules.currency
        ],
    )?;
    Ok(())
}

/// What is known of a market; nothing in it when it was never read.
pub fn rules_of(conn: &Connection, epic: &str) -> Result<Rules, AppError> {
    let read: Option<(String, Rules)> = conn
        .query_row(
            "SELECT bands, min_size, contract_size, currency FROM lev_market_rules WHERE epic = ?1",
            [epic],
            |row| {
                Ok((
                    row.get(0)?,
                    Rules {
                        bands: Vec::new(),
                        min_size: row.get(1)?,
                        contract_size: row.get(2)?,
                        currency: row.get(3)?,
                    },
                ))
            },
        )
        .optional()?;
    let Some((text, rules)) = read else {
        return Ok(Rules::default());
    };
    let bands: Vec<(f64, Option<f64>, f64)> = serde_json::from_str(&text).unwrap_or_default();
    Ok(Rules {
        bands: bands
            .into_iter()
            .map(|(min, max, rate)| Band { min, max, rate })
            .collect(),
        ..rules
    })
}

/// The markets whose rules are known, by their code and their name: those held, and those tried.
pub fn markets_known(conn: &Connection) -> Result<Vec<(String, String)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT r.epic, i.name FROM lev_market_rules r JOIN lev_instruments i ON i.epic = r.epic
         ORDER BY i.name, r.epic",
    )?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The days of crisis, with what the person changed in them.
pub fn crises_of(conn: &Connection) -> Result<[Crisis; 4], AppError> {
    let mut statement = conn.prepare("SELECT crisis, family, move FROM lev_crises")?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut crises = CRISES;
    for (code, family, percent) in rows {
        let place = Family::ALL.iter().position(|one| one.code() == family);
        let crisis = crises.iter_mut().find(|crisis| crisis.code == code);
        if let (Some(crisis), Some(place)) = (crisis, place) {
            crisis.moves[place] = percent;
        }
    }
    Ok(crises)
}

/// Writes the move of a family in a crisis, or gives it back the one Vigie starts from.
pub fn set_crisis(
    conn: &Connection,
    crisis: &str,
    family: &str,
    percent: Option<f64>,
) -> Result<(), AppError> {
    let known = CRISES.iter().any(|one| one.code == crisis);
    let allowed = Family::of_code(family)
        .is_some_and(|family| percent.is_none_or(|percent| move_allowed(family, percent)));
    if !known || !allowed {
        return Err(AppError::Invalid("mouvement impossible".into()));
    }
    match percent {
        Some(percent) => conn.execute(
            "INSERT INTO lev_crises(crisis, family, move) VALUES(?1, ?2, ?3)
             ON CONFLICT(crisis, family) DO UPDATE SET move = ?3",
            params![crisis, family, percent],
        )?,
        None => conn.execute(
            "DELETE FROM lev_crises WHERE crisis = ?1 AND family = ?2",
            params![crisis, family],
        )?,
    };
    Ok(())
}

/// The markets held by a connection whose rules were not read since `since`.
pub fn epics_without_rules(
    conn: &Connection,
    connection_id: &str,
    since: i64,
) -> Result<Vec<String>, AppError> {
    let mut statement = conn.prepare(
        "SELECT DISTINCT p.epic FROM lev_positions p
         JOIN lev_accounts a ON a.id = p.account_id
         LEFT JOIN lev_market_rules r ON r.epic = p.epic
         WHERE a.connection_id = ?1 AND (r.read_at IS NULL OR r.read_at < ?2) ORDER BY p.epic",
    )?;
    let rows = statement
        .query_map(params![connection_id, since], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
}

/// The capital and the margin of an account at the last reading of each UTC day since `since`,
/// the oldest first.
pub fn daily_figures(
    conn: &Connection,
    account_id: &str,
    since: i64,
) -> Result<Vec<(i64, f64, f64)>, AppError> {
    let mut statement = conn.prepare(
        "SELECT as_of, balance + profit_loss, deposit FROM lev_balances
         WHERE account_id = ?1 AND as_of IN (
           SELECT MAX(as_of) FROM lev_balances WHERE account_id = ?1 AND as_of >= ?2
           GROUP BY as_of / 86400)
         ORDER BY as_of",
    )?;
    let rows = statement
        .query_map(params![account_id, since], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    async fn base() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO lev_accounts VALUES('ig:A', 'ig', 'A', 'CFD', 'x', 'EUR');
                 INSERT INTO lev_instruments VALUES('E', 'M', NULL, 'EUR', 1);
                 INSERT INTO lev_positions(account_id, deal_id, epic, direction, size, open_level, currency)
                   VALUES('ig:A', 'D1', 'E', 'BUY', 2, 100, 'EUR');",
            )?;
            Ok(())
        })
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn a_limit_is_set_changed_and_removed_and_a_strange_one_refused() {
        base()
            .await
            .call(|conn| {
                assert_eq!(limits_of(conn, "ig:A")?, Limits::default());
                set_limit(conn, "ig:A", "MARGIN", Some(50.0))?;
                set_limit(conn, "ig:A", "MARGIN", Some(40.0))?;
                set_limit(conn, "ig:A", "MOVEMENT", Some(10.0))?;
                set_limit(conn, "ig:A", "MOVEMENT", None)?;
                assert_eq!(
                    limits_of(conn, "ig:A")?,
                    Limits {
                        margin: Some(40.0),
                        ..Limits::default()
                    }
                );
                for value in [0.0, -1.0, 101.0, f64::NAN] {
                    assert!(set_limit(conn, "ig:A", "MARGIN", Some(value)).is_err());
                }
                assert!(set_limit(conn, "ig:A", "AUTRE", Some(5.0)).is_err());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_plan_and_the_rules_are_kept_and_go_with_the_connection() {
        base()
            .await
            .call(|conn| {
                set_defence(conn, "ig:A", 75, " Couper la moitié ")?;
                set_defence(conn, "ig:A", 90, "x")?;
                set_defence(conn, "ig:A", 90, "  ")?;
                assert_eq!(defence_of(conn, "ig:A", 75)?, "Couper la moitié");
                assert_eq!(defence_of(conn, "ig:A", 90)?, "");
                assert_eq!(epics_without_rules(conn, "ig", 100)?, ["E"]);
                let bands = [
                    Band {
                        min: 0.0,
                        max: Some(10.0),
                        rate: 5.0,
                    },
                    Band {
                        min: 10.0,
                        max: None,
                        rate: 7.5,
                    },
                ];
                let rules = Rules {
                    bands: bands.to_vec(),
                    min_size: Some(0.01),
                    contract_size: Some(10.0),
                    currency: Some("EUR".into()),
                };
                write_rules(conn, "E", &rules, 100)?;
                assert_eq!(rules_of(conn, "E")?, rules);
                assert_eq!(rules_of(conn, "Z")?, Rules::default());
                assert_eq!(markets_known(conn)?, [("E".into(), "M".into())]);
                assert!(epics_without_rules(conn, "ig", 100)?.is_empty());
                assert_eq!(epics_without_rules(conn, "ig", 101)?, ["E"]);
                // Another environment: the accounts and what was set for them go.
                set_limit(conn, "ig:A", "MARGIN", Some(50.0))?;
                crate::db::leverage::forget_connection(conn, "ig")?;
                assert_eq!(limits_of(conn, "ig:A")?, Limits::default());
                assert_eq!(defence_of(conn, "ig:A", 75)?, "");
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_figures_of_a_day_are_its_last_ones() {
        base()
            .await
            .call(|conn| {
                conn.execute_batch(
                    "INSERT INTO lev_balances VALUES
                       ('ig:A', 86400, 1000, 100, 0, 0), ('ig:A', 90000, 1000, 200, -50, 0),
                       ('ig:A', 172800, 1000, 300, 10, 0), ('ig:A', 10, 5, 5, 5, 5);",
                )?;
                assert_eq!(
                    daily_figures(conn, "ig:A", 86_400)?,
                    [(90_000, 950.0, 200.0), (172_800, 1_010.0, 300.0)]
                );
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_crisis_changes_one_move_and_gives_it_back() {
        base()
            .await
            .call(|conn| {
                assert_eq!(crises_of(conn)?, CRISES);
                set_crisis(conn, "OIL", "COMMODITY", Some(-40.0))?;
                set_crisis(conn, "OIL", "COMMODITY", Some(-30.0))?;
                let changed = crises_of(conn)?;
                assert_eq!(changed[1].moves, [-8.0, -9.0, -30.0, 1.0, -8.0]);
                assert_eq!(changed[0], CRISES[0]);
                set_crisis(conn, "OIL", "COMMODITY", None)?;
                assert_eq!(crises_of(conn)?, CRISES);
                assert!(set_crisis(conn, "AUTRE", "INDEX", Some(1.0)).is_err());
                assert!(set_crisis(conn, "OIL", "AUTRE", None).is_err());
                assert!(set_crisis(conn, "OIL", "INDEX", Some(-100.0)).is_err());
                assert!(set_crisis(conn, "OIL", "CURRENCY", Some(-5.0)).is_err());
                Ok(())
            })
            .await
            .unwrap();
    }
}
