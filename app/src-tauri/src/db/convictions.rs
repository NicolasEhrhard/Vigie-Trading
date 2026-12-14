//! The user's convictions. A draft can be rewritten; a validated version never is: a change
//! is a new revision with its reason. Reviews keep a copy of the facts they were made on.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::domain::convictions::State;
use crate::domain::dossier::Metric;
use crate::error::AppError;

const MAX_TEXT: usize = 4_000;
const MAX_CHECKS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Direction {
    Below,
    Above,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Check {
    #[serde(skip_deserializing)]
    pub id: i64,
    /// Empty for a new check; kept from one version to the next.
    pub key: String,
    pub text: String,
    pub metric: Option<Metric>,
    pub unit: Option<String>,
    pub threshold: Option<f64>,
    pub direction: Option<Direction>,
    pub periods: Option<u32>,
    pub source: Option<String>,
    #[serde(skip_deserializing)]
    pub reviews: Vec<Review>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: i64,
    pub created_at: i64,
    pub state: State,
    pub observed_day: Option<NaiveDate>,
    pub observation: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Text {
    pub horizon: String,
    pub thesis: String,
    pub counter: String,
    pub falsifier: String,
    pub notes: Option<String>,
    pub change_reason: Option<String>,
    pub next_review: Option<NaiveDate>,
    pub scenario_id: Option<i64>,
    pub checks: Vec<Check>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: i64,
    pub revision: i64,
    pub created_at: i64,
    pub validated_at: Option<i64>,
    #[serde(flatten)]
    pub text: Text,
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Confirmed => "CONFIRMED",
        State::Watch => "WATCH",
        State::Contradicted => "CONTRADICTED",
        State::Insufficient => "INSUFFICIENT",
    }
}

fn state_of(name: &str) -> State {
    match name {
        "CONFIRMED" => State::Confirmed,
        "WATCH" => State::Watch,
        "CONTRADICTED" => State::Contradicted,
        _ => State::Insufficient,
    }
}

fn metric_name(metric: Metric) -> &'static str {
    match metric {
        Metric::Eps => "EPS",
        Metric::Revenue => "REVENUE",
        Metric::GrossMargin => "GROSS_MARGIN",
        Metric::OperatingMargin => "OPERATING_MARGIN",
    }
}

fn metric_of(name: &str) -> Option<Metric> {
    Metric::parse(&name.to_lowercase())
}

fn kept(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn check_text(text: &Text, validate: bool, revision: i64) -> Result<(), AppError> {
    let invalid = |message: &str| Err(AppError::Invalid(message.to_owned()));
    let required = [&text.thesis, &text.horizon, &text.counter, &text.falsifier];
    let written = [
        Some(text.thesis.as_str()),
        Some(text.horizon.as_str()),
        Some(text.counter.as_str()),
        Some(text.falsifier.as_str()),
        text.notes.as_deref(),
        text.change_reason.as_deref(),
    ];
    if written
        .iter()
        .flatten()
        .any(|value| value.chars().count() > MAX_TEXT)
    {
        return invalid("Un texte dépasse 4 000 caractères.");
    }
    if text.checks.len() > MAX_CHECKS {
        return invalid("Dix critères au plus.");
    }
    let mut keys = BTreeSet::new();
    for check in &text.checks {
        if check.text.trim().is_empty() || check.text.chars().count() > MAX_TEXT {
            return invalid("Chaque critère a un texte.");
        }
        if !check.key.is_empty() && !keys.insert(check.key.as_str()) {
            return invalid("Deux critères ont le même identifiant.");
        }
        let measured = [
            check.metric.is_some(),
            check.threshold.is_some_and(f64::is_finite),
            check.direction.is_some(),
            check.periods.is_some_and(|n| (1..=8).contains(&n)),
        ];
        if measured.iter().any(|set| *set) && !measured.iter().all(|set| *set) {
            return invalid(
                "Un critère mesuré demande la mesure, le seuil, le sens et de 1 à 8 périodes.",
            );
        }
    }
    if validate {
        if required.iter().any(|value| value.trim().is_empty()) {
            return invalid("Réponds aux quatre questions avant de valider.");
        }
        if revision > 1 && kept(&text.change_reason).is_none() {
            return invalid("Dis pourquoi tu changes avant de valider cette révision.");
        }
    }
    Ok(())
}

fn last(conn: &Connection, isin: &str) -> Result<Option<(i64, i64, bool)>, AppError> {
    Ok(conn
        .query_row(
            "SELECT id, revision, validated_at IS NOT NULL FROM conviction_versions
             WHERE isin = ?1 ORDER BY revision DESC LIMIT 1",
            params![isin],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Writes the draft, or a new revision after a validated one; validates it when asked.
/// `base` is the revision the screen started from (0 for none).
pub fn save(
    conn: &mut Connection,
    isin: &str,
    text: &Text,
    base: i64,
    validate: bool,
    now: i64,
) -> Result<i64, AppError> {
    let tx = conn.transaction()?;
    let latest = last(&tx, isin)?;
    if latest.map_or(0, |(_, revision, _)| revision) != base {
        return Err(AppError::Invalid(
            "La conviction a changé dans une autre fenêtre. Recharge-la avant d'enregistrer."
                .to_owned(),
        ));
    }
    // A draft is rewritten in place; a validated version gets a successor.
    let (draft, revision) = match latest {
        Some((id, revision, false)) => (Some(id), revision),
        Some((_, revision, true)) => (None, revision + 1),
        None => (None, 1),
    };
    check_text(text, validate, revision)?;
    if let Some(id) = draft {
        tx.execute("DELETE FROM conviction_versions WHERE id = ?1", params![id])?;
    }
    let scenario: Option<i64> = match text.scenario_id {
        Some(id) => tx
            .query_row(
                "SELECT id FROM scenario_sets WHERE id = ?1 AND isin = ?2",
                params![id, isin],
                |row| row.get(0),
            )
            .optional()?,
        None => None,
    };
    tx.execute(
        "INSERT INTO conviction_versions(isin, revision, created_at, validated_at, horizon,
           thesis, counter, falsifier, notes, change_reason, next_review, scenario_id)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            isin,
            revision,
            now,
            validate.then_some(now),
            text.horizon.trim(),
            text.thesis.trim(),
            text.counter.trim(),
            text.falsifier.trim(),
            kept(&text.notes),
            kept(&text.change_reason),
            text.next_review.map(|day| day.to_string()),
            scenario,
        ],
    )?;
    let version = tx.last_insert_rowid();
    let mut used: BTreeSet<String> = text.checks.iter().map(|c| c.key.clone()).collect();
    // Keys of earlier versions are never given to another check.
    {
        let mut statement = tx.prepare(
            "SELECT DISTINCT c.key FROM conviction_checks c
             JOIN conviction_versions v ON v.id = c.version_id WHERE v.isin = ?1",
        )?;
        for key in statement.query_map(params![isin], |row| row.get::<_, String>(0))? {
            used.insert(key?);
        }
    }
    let mut next = 1;
    for (position, check) in text.checks.iter().enumerate() {
        let key = if check.key.is_empty() {
            while used.contains(&format!("c{next}")) {
                next += 1;
            }
            let key = format!("c{next}");
            used.insert(key.clone());
            key
        } else {
            check.key.clone()
        };
        tx.execute(
            "INSERT INTO conviction_checks(version_id, key, position, text, metric, unit,
               threshold, direction, periods, source)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                version,
                key,
                position as i64,
                check.text.trim(),
                check.metric.map(metric_name),
                kept(&check.unit),
                check.threshold,
                check.direction.map(|d| match d {
                    Direction::Below => "BELOW",
                    Direction::Above => "ABOVE",
                }),
                check.periods,
                kept(&check.source),
            ],
        )?;
    }
    tx.commit()?;
    Ok(revision)
}

fn reviews(conn: &Connection, check_id: i64) -> Result<Vec<Review>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, created_at, state, observed_day, observation, reason
         FROM conviction_reviews WHERE check_id = ?1 ORDER BY created_at, id",
    )?;
    let found = statement
        .query_map(params![check_id], |row| {
            Ok(Review {
                id: row.get(0)?,
                created_at: row.get(1)?,
                state: state_of(&row.get::<_, String>(2)?),
                observed_day: row
                    .get::<_, Option<String>>(3)?
                    .and_then(|day| day.parse().ok()),
                observation: row.get(4)?,
                reason: row.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

fn checks(conn: &Connection, version_id: i64) -> Result<Vec<Check>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, key, text, metric, unit, threshold, direction, periods, source
         FROM conviction_checks WHERE version_id = ?1 ORDER BY position",
    )?;
    let mut found: Vec<Check> = statement
        .query_map(params![version_id], |row| {
            Ok(Check {
                id: row.get(0)?,
                key: row.get(1)?,
                text: row.get(2)?,
                metric: row
                    .get::<_, Option<String>>(3)?
                    .and_then(|name| metric_of(&name)),
                unit: row.get(4)?,
                threshold: row.get(5)?,
                direction: row.get::<_, Option<String>>(6)?.map(|d| {
                    if d == "BELOW" {
                        Direction::Below
                    } else {
                        Direction::Above
                    }
                }),
                periods: row.get(7)?,
                source: row.get(8)?,
                reviews: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    for check in &mut found {
        check.reviews = reviews(conn, check.id)?;
    }
    Ok(found)
}

/// Every version of an instrument, the latest first.
pub fn list(conn: &Connection, isin: &str) -> Result<Vec<Version>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, revision, created_at, validated_at, horizon, thesis, counter, falsifier,
                notes, change_reason, next_review, scenario_id
         FROM conviction_versions WHERE isin = ?1 ORDER BY revision DESC",
    )?;
    let mut found: Vec<Version> = statement
        .query_map(params![isin], |row| {
            Ok(Version {
                id: row.get(0)?,
                revision: row.get(1)?,
                created_at: row.get(2)?,
                validated_at: row.get(3)?,
                text: Text {
                    horizon: row.get(4)?,
                    thesis: row.get(5)?,
                    counter: row.get(6)?,
                    falsifier: row.get(7)?,
                    notes: row.get(8)?,
                    change_reason: row.get(9)?,
                    next_review: row
                        .get::<_, Option<String>>(10)?
                        .and_then(|day| day.parse().ok()),
                    scenario_id: row.get(11)?,
                    checks: Vec::new(),
                },
            })
        })?
        .collect::<Result<_, _>>()?;
    for version in &mut found {
        version.text.checks = checks(conn, version.id)?;
    }
    Ok(found)
}

/// The validated version that existed at an instant: a conviction written later says
/// nothing of an earlier decision.
pub fn known_at(conn: &Connection, isin: &str, instant: i64) -> Result<Option<i64>, AppError> {
    Ok(conn
        .query_row(
            "SELECT revision FROM conviction_versions
             WHERE isin = ?1 AND validated_at <= ?2 ORDER BY revision DESC LIMIT 1",
            params![isin, instant],
            |row| row.get(0),
        )
        .optional()?)
}

/// What a check of a validated version measures.
pub fn check_of(conn: &Connection, isin: &str, check_id: i64) -> Result<Check, AppError> {
    let version: Option<i64> = conn
        .query_row(
            "SELECT v.id FROM conviction_checks c
             JOIN conviction_versions v ON v.id = c.version_id
             WHERE c.id = ?1 AND v.isin = ?2 AND v.validated_at IS NOT NULL",
            params![check_id, isin],
            |row| row.get(0),
        )
        .optional()?;
    let missing = || AppError::Invalid("Ce critère n'est pas d'une version validée.".to_owned());
    checks(conn, version.ok_or_else(missing)?)?
        .into_iter()
        .find(|check| check.id == check_id)
        .ok_or_else(missing)
}

/// The user's own verdict on a check, with the facts seen then.
pub fn review(
    conn: &Connection,
    check_id: i64,
    state: State,
    observed_day: Option<NaiveDate>,
    observation: &str,
    reason: Option<&str>,
    now: i64,
) -> Result<(), AppError> {
    let reason = reason.map(str::trim).filter(|text| !text.is_empty());
    if reason.is_some_and(|text| text.chars().count() > MAX_TEXT) {
        return Err(AppError::Invalid(
            "Un texte dépasse 4 000 caractères.".to_owned(),
        ));
    }
    conn.execute(
        "INSERT INTO conviction_reviews(check_id, created_at, state, observed_day, observation,
           reason) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            check_id,
            now,
            state_name(state),
            observed_day.map(|day| day.to_string()),
            observation,
            reason
        ],
    )?;
    Ok(())
}

/// Erases every version, check and review of an instrument; the screen confirms first.
pub fn delete(conn: &Connection, isin: &str) -> Result<usize, AppError> {
    Ok(conn.execute(
        "DELETE FROM conviction_versions WHERE isin = ?1",
        params![isin],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn text(thesis: &str) -> Text {
        Text {
            horizon: "3 ans".into(),
            thesis: thesis.into(),
            counter: "La concurrence".into(),
            falsifier: "Les marges baissent".into(),
            checks: vec![Check {
                text: "Marge opérationnelle sous 15 % deux trimestres".into(),
                metric: Some(Metric::OperatingMargin),
                threshold: Some(15.0),
                direction: Some(Direction::Below),
                periods: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn keeps_what_was_known_after_two_revisions() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            // A draft is rewritten, not stacked.
            assert_eq!(save(conn, "X", &text("brouillon"), 0, false, 10)?, 1);
            assert_eq!(save(conn, "X", &text("première"), 1, true, 20)?, 1);
            // A second window still on revision 0 is refused.
            assert!(save(conn, "X", &text("autre"), 0, true, 25).is_err());
            // A revision needs its reason.
            assert!(save(conn, "X", &text("seconde"), 1, true, 30).is_err());
            let mut second = text("seconde");
            second.change_reason = Some("Nouveau rapport".into());
            second.checks = list(conn, "X")?[0].text.checks.clone();
            assert_eq!(save(conn, "X", &second, 1, true, 30)?, 2);
            let mut third = text("troisième");
            third.change_reason = Some("Encore".into());
            assert_eq!(save(conn, "X", &third, 2, true, 40)?, 3);

            let versions = list(conn, "X")?;
            let theses: Vec<&str> = versions.iter().map(|v| v.text.thesis.as_str()).collect();
            assert_eq!(theses, ["troisième", "seconde", "première"]);
            assert_eq!(versions[2].text.checks[0].key, "c1");
            assert_eq!(versions[1].text.checks[0].key, "c1");
            // A check written anew does not take the key of an earlier one.
            assert_eq!(versions[0].text.checks[0].key, "c2");
            assert_eq!(known_at(conn, "X", 15)?, None);
            assert_eq!(known_at(conn, "X", 29)?, Some(1));
            assert_eq!(known_at(conn, "X", 40)?, Some(3));

            let old = versions[2].text.checks[0].id;
            assert_eq!(check_of(conn, "X", old)?.periods, Some(2));
            assert!(check_of(conn, "Y", old).is_err());
            review(
                conn,
                old,
                State::Watch,
                None,
                "14 % au T3",
                Some("à suivre"),
                50,
            )?;
            assert_eq!(
                list(conn, "X")?[2].text.checks[0].reviews[0].state,
                State::Watch
            );
            assert_eq!(delete(conn, "X")?, 3);
            let left: i64 = conn.query_row(
                "SELECT (SELECT count(*) FROM conviction_checks)
                      + (SELECT count(*) FROM conviction_reviews)",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(left, 0);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[test]
    fn a_draft_may_be_partial_but_not_a_half_measured_check() {
        let partial = Text {
            thesis: "à finir".into(),
            ..Default::default()
        };
        assert!(check_text(&partial, false, 1).is_ok());
        assert!(check_text(&partial, true, 1).is_err());
        let mut half = text("x");
        half.checks[0].threshold = None;
        assert!(check_text(&half, false, 1).is_err());
    }
}
