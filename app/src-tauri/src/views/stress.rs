//! What the portfolio is exposed to, company by company and sector by sector, as the
//! simulation reads it.

use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::State;

use crate::db::repo::Whose;
use crate::domain::stress::{self, Exposure, Inside};
use crate::error::AppError;
use crate::state::AppState;
use crate::views::bilan;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldLine {
    isin: String,
    name: String,
    class: stress::Class,
    #[serde(skip_serializing_if = "Option::is_none")]
    sector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    /// For a fund: how its content is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Content>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    /// VERIFIED, INDICATIVE, APPROXIMATE, ESTIMATED, COLLATERAL or UNKNOWN.
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    as_of: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    age_days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    coverage_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

fn content(position: &stress::Position, today: NaiveDate) -> Content {
    let nothing = |state| Content {
        state,
        as_of: None,
        age_days: None,
        coverage_pct: None,
        source: None,
    };
    match &position.composition {
        Some(composition) => Content {
            state: match (composition.exposure, composition.as_of) {
                (Exposure::Collateral, _) => "COLLATERAL",
                (_, None) => "INDICATIVE",
                (Exposure::Index, _) => "APPROXIMATE",
                _ => "VERIFIED",
            },
            as_of: composition.as_of,
            age_days: composition.as_of.map(|day| (today - day).num_days()),
            coverage_pct: Some(composition.coverage() * 100.0),
            source: Some(composition.source.clone()),
        },
        None if !position.fund_sectors.is_empty() && !position.synthetic => nothing("ESTIMATED"),
        None => nothing("UNKNOWN"),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureView {
    issuer_keys: HashMap<String, String>,
    valued_on: NaiveDate,
    lines: Vec<HeldLine>,
    inside: Inside,
    sectors_choices: Vec<String>,
}

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

#[tauri::command]
pub async fn exposure_get(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
) -> Result<ExposureView, AppError> {
    let whose = Whose::Of(connection);
    let positions = bilan::stress_positions(&state, &whose, &scope).await?;
    Ok(exposure_view(&positions, today()))
}

pub(crate) fn exposure_view(positions: &[stress::Position], today: NaiveDate) -> ExposureView {
    let inside = stress::exposure(positions);
    ExposureView {
        issuer_keys: stress::issuers(positions),
        valued_on: today,
        sectors_choices: inside
            .sectors
            .iter()
            .map(|(name, _)| name.clone())
            .collect(),
        lines: positions
            .iter()
            .map(|position| HeldLine {
                isin: position.isin.clone(),
                name: position.name.clone(),
                class: position.class,
                sector: position.sector.clone(),
                value: position.value,
                content: (position.class == stress::Class::Fund).then(|| content(position, today)),
            })
            .collect(),
        inside,
    }
}
