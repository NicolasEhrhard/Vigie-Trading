//! The allocation of the Bilan against the target the user set (PLAN-6 § 5.3).

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use tauri::State;

use crate::broker::catalogue::TRADE_REPUBLIC_CONNECTION;
use crate::commands::today;
use crate::db::choices::{self as store, SavedTarget};
use crate::db::repo::Whose;
use crate::db::Db;
use crate::domain::allocation::{self, Comparison, Target};
use crate::error::AppError;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::bilan::{read_everything, scope_allocation, Allocation, NOT_SPREAD};

const SCOPES: [&str; 4] = ["ALL", "PEA", "CTO", "CRYPTO"];
const AXES: [&str; 4] = ["account", "kind", "sector", "country"];

fn check(scope: &str, axis: &str) -> Result<(), AppError> {
    if !SCOPES.contains(&scope) || !AXES.contains(&axis) {
        return Err(AppError::Invalid(format!(
            "unknown scope or axis: {scope} {axis}"
        )));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    comparison: Comparison,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved: Option<SavedTarget>,
}

fn groups_of(allocation: Allocation, axis: &str) -> Vec<(String, f64)> {
    let groups = match axis {
        "account" => allocation.account,
        "kind" => allocation.kind,
        "sector" => allocation.sector,
        _ => allocation.country,
    };
    groups
        .into_iter()
        .map(|group| (group.label, group.value))
        .collect()
}

/// The connection a target belongs to.
fn owner(whose: &Whose) -> &str {
    whose.connection().unwrap_or(TRADE_REPUBLIC_CONNECTION)
}

#[tauri::command]
pub async fn allocation_target(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    axis: String,
) -> Result<TargetView, AppError> {
    let whose = Whose::Of(connection);
    target_at(&state.db, &whose, &state.prices, &scope, &axis, today()).await
}

pub(crate) async fn target_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    axis: &str,
    today: NaiveDate,
) -> Result<TargetView, AppError> {
    check(scope, axis)?;
    let (entries, known, saved) = db
        .call({
            let (scope, axis, whose) = (scope.to_owned(), axis.to_owned(), whose.clone());
            move |conn| {
                let (entries, known) = read_everything(conn, &whose, today)?;
                let saved = store::target_get(conn, owner(&whose), &scope, &axis)?;
                Ok((entries, known, saved))
            }
        })
        .await?;
    let groups = groups_of(scope_allocation(&entries, &known, prices, scope), axis);
    Ok(TargetView {
        comparison: allocation::compare(
            &groups,
            &NOT_SPREAD,
            saved.as_ref().map(|saved| saved.rows.as_slice()),
        ),
        saved,
    })
}

#[tauri::command]
pub async fn allocation_target_save(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    axis: String,
    rows: Vec<Target>,
    base_revision: Option<u32>,
) -> Result<u32, AppError> {
    let whose = Whose::Of(connection);
    check(&scope, &axis)?;
    let rows: Vec<Target> = rows
        .into_iter()
        .map(|row| Target {
            label: row.label.trim().to_owned(),
            pct: row.pct,
        })
        .collect();
    allocation::check(&rows).map_err(AppError::Invalid)?;
    if rows
        .iter()
        .any(|row| NOT_SPREAD.contains(&row.label.as_str()))
    {
        return Err(AppError::Invalid(
            "La part non ventilée ne reçoit pas de cible.".into(),
        ));
    }
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| {
            store::target_save(
                conn,
                owner(&whose),
                &scope,
                &axis,
                &rows,
                base_revision,
                now,
            )
        })
        .await
}
