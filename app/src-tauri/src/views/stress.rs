//! « Et si ? » (PLAN-5 § 5.5 and § 5.6). The computations read what is kept and ask nothing of
//! the network; the history of past prices is fetched only by its own command.

use std::collections::{BTreeMap, HashMap};

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::funds::{self, Snapshot};
use crate::db::repo;
use crate::domain::stress::{
    self, Composition, Exposure, History, Inside, Replay, Request, Stressed,
};
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::market::{fund_import, YAHOO};
use crate::state::AppState;
use crate::views::fiche::daily_closes;
use crate::views::{bilan, fiche};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldLine {
    isin: String,
    name: String,
    class: stress::Class,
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
    scope: String,
) -> Result<ExposureView, AppError> {
    let positions = bilan::stress_positions(&state, &scope).await?;
    let today = today();
    let inside = stress::exposure(&positions);
    Ok(ExposureView {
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
                value: position.value,
                content: (position.class == stress::Class::Fund).then(|| content(position, today)),
            })
            .collect(),
        inside,
    })
}

#[tauri::command]
pub async fn stress_preview(
    state: State<'_, AppState>,
    scope: String,
    request: Request,
) -> Result<Stressed, AppError> {
    stress::preview(&bilan::stress_positions(&state, &scope).await?, &request)
}

/// The Yahoo pair that gives the currency of a series for one euro.
fn pair(currency: &str) -> Option<String> {
    let code = currency.to_ascii_uppercase();
    (code != "EUR").then(|| format!("EUR{code}=X"))
}

/// The series of each line: `(isin, source, symbol, currency pair)`.
async fn series_of(
    state: &AppState,
    isins: Vec<String>,
) -> Result<Vec<(String, String, String, Option<String>)>, AppError> {
    state
        .db
        .call(move |conn| {
            let mut found = Vec::new();
            for isin in isins {
                if let Some(series) = fiche::series_of(conn, &isin)? {
                    // Binance pairs are quoted in euros.
                    let currency = repo::source_currency(conn, &series.source, &series.symbol)?
                        .unwrap_or_else(|| "EUR".into());
                    found.push((isin, series.source, series.symbol, pair(&currency)));
                }
            }
            Ok(found)
        })
        .await
}

/// Asks the chosen exchanges for their daily prices since the start, at the user's request.
/// Returns how many series could not be read.
#[tauri::command]
pub async fn stress_history(state: State<'_, AppState>, scope: String) -> Result<usize, AppError> {
    let positions = bilan::stress_positions(&state, &scope).await?;
    let series = series_of(
        &state,
        positions.iter().map(|one| one.isin.clone()).collect(),
    )
    .await?;
    let mut wanted: BTreeMap<(String, String), ()> = BTreeMap::new();
    for (_, source, symbol, pair) in series {
        wanted.insert((source, symbol), ());
        if let Some(pair) = pair {
            wanted.insert((YAHOO.to_owned(), pair), ());
        }
    }
    let mut failed = 0;
    for (source, symbol) in wanted.into_keys() {
        // A failure is recorded by the request; what is cached still serves.
        if state
            .market
            .refresh(&source, &symbol, Interval::D1, false)
            .await
            .is_err()
        {
            failed += 1;
        }
    }
    Ok(failed)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayView {
    #[serde(flatten)]
    replay: Replay,
    /// What the accounts really did over the window, when they already existed.
    #[serde(skip_serializing_if = "Option::is_none")]
    lived_pct: Option<f64>,
}

/// The product of the daily returns of the window, when the history starts before it.
fn lived(returns: &[(NaiveDate, f64)], from: NaiveDate, to: NaiveDate) -> Option<f64> {
    if returns.first()?.0 > from || returns.last()?.0 < to - chrono::Days::new(5) {
        return None;
    }
    let total = returns
        .iter()
        .filter(|(day, _)| *day > from && *day <= to)
        .fold(1.0, |total, (_, value)| total * (1.0 + value));
    Some((total - 1.0) * 100.0)
}

#[tauri::command]
pub async fn stress_replay(
    state: State<'_, AppState>,
    scope: String,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<ReplayView, AppError> {
    let positions = bilan::stress_positions(&state, &scope).await?;
    let series = series_of(
        &state,
        positions.iter().map(|one| one.isin.clone()).collect(),
    )
    .await?;
    let mut histories: HashMap<String, History> = HashMap::new();
    for (isin, source, symbol, pair) in series {
        let closes = daily_closes(&state.market.cached(&source, &symbol, Interval::D1).await?);
        let per_euro = match pair {
            Some(pair) => Some(daily_closes(
                &state.market.cached(YAHOO, &pair, Interval::D1).await?,
            )),
            None => None,
        };
        histories.insert(isin, History { closes, per_euro });
    }
    let replay = stress::replay(&positions, &histories, from, to)?;
    let returns = state
        .db
        .call(move |conn| bilan::portfolio_returns(conn, &scope, today()))
        .await?;
    Ok(ReplayView {
        lived_pct: lived(&returns, from, to),
        replay,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundMeta {
    source: String,
    as_of: Option<NaiveDate>,
    exposure: Exposure,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundReport {
    errors: Vec<String>,
    warnings: Vec<String>,
    lines: usize,
    coverage_pct: f64,
    /// The very same composition was already imported.
    duplicate: bool,
}

/// Reads a composition; written only with `commit`, and only when nothing is wrong.
#[tauri::command]
pub async fn fund_import(
    state: State<'_, AppState>,
    isin: String,
    meta: FundMeta,
    text: String,
    commit: bool,
) -> Result<FundReport, AppError> {
    if text.len() > 3_000_000 {
        return Err(AppError::Invalid("Fichier trop gros.".into()));
    }
    if meta.source.trim().is_empty() {
        return Err(AppError::Invalid("Indique d'où vient le fichier.".into()));
    }
    if meta.as_of.is_some_and(|day| day > today()) {
        return Err(AppError::Invalid(
            "La date d'effet est dans le futur.".into(),
        ));
    }
    let file = match fund_import::read(&text) {
        Ok(file) => file,
        Err(errors) => {
            return Ok(FundReport {
                errors,
                warnings: Vec::new(),
                lines: 0,
                coverage_pct: 0.0,
                duplicate: false,
            })
        }
    };
    let composition = Composition {
        source: meta.source.trim().chars().take(200).collect(),
        as_of: meta.as_of,
        exposure: meta.exposure,
        parts: file.parts,
    };
    let mut report = FundReport {
        errors: Vec::new(),
        warnings: file.warnings,
        lines: composition.parts.len(),
        coverage_pct: composition.coverage() * 100.0,
        duplicate: false,
    };
    if commit {
        let now = Utc::now().timestamp();
        report.duplicate = !state
            .db
            .call(move |conn| funds::save(conn, &isin, &composition, now))
            .await?;
    }
    Ok(report)
}

#[tauri::command]
pub async fn fund_list(state: State<'_, AppState>) -> Result<Vec<Snapshot>, AppError> {
    state.db.call(|conn| funds::list(conn)).await
}

#[tauri::command]
pub async fn fund_delete(state: State<'_, AppState>, id: i64) -> Result<usize, AppError> {
    state.db.call(move |conn| funds::delete(conn, id)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_lived_return_only_when_the_account_existed() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let returns = vec![
            (day("2022-01-03"), 0.10),
            (day("2022-01-04"), -0.10),
            (day("2022-01-05"), 0.02),
        ];
        let found = lived(&returns, day("2022-01-03"), day("2022-01-05")).unwrap();
        assert!((found - (0.9 * 1.02 - 1.0) * 100.0).abs() < 1e-9);
        assert_eq!(lived(&returns, day("2021-06-01"), day("2022-01-05")), None);
        assert_eq!(lived(&returns, day("2022-01-03"), day("2022-03-01")), None);
        assert_eq!(pair("usd").as_deref(), Some("EURUSD=X"));
        assert_eq!(pair("EUR"), None);
    }
}
