//! « Attentes et résultats » (PLAN-5 § 5.1): the dossier of a period, the import of a file
//! and what the user alone decides about what is kept.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::db::{expectations as store, repo};
use crate::domain::bilan::paris_day;
use crate::domain::dossier::{self, Guidance, Metric, Outlook, Period};
use crate::domain::earnings;
use crate::domain::expectations::{
    self, Basis, Estimate, Line, Origin, PeriodKind, Reported, Stamp,
};
use crate::error::AppError;
use crate::events;
use crate::market::candles::Interval;
use crate::market::{fundamentals, YAHOO};
use crate::state::AppState;
use crate::tr::models::StockDetails;
use crate::views::evenements::update_in_background;
use crate::views::fiche::{self, STOCK_DETAILS};

/// A file of a few thousand lines is far more than a portfolio needs.
const IMPORT_LIMIT: usize = 1_000_000;

/// Comparators with no dividend in them, like the closes of a stock: same currency, same
/// convention.
pub(crate) fn comparator(
    symbol: &str,
    currency: Option<&str>,
) -> Option<(&'static str, &'static str)> {
    match currency? {
        "USD" => Some(("^GSPC", "S&P 500 (sans dividendes)")),
        "EUR" if symbol.ends_with(".PA") => Some(("^FCHI", "CAC 40 (sans dividendes)")),
        "EUR" => Some(("^STOXX50E", "Euro Stoxx 50 (sans dividendes)")),
        _ => None,
    }
}

#[derive(Debug, Serialize)]
pub struct Comparator {
    symbol: &'static str,
    label: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DossierView {
    /// False for a fund or a crypto-currency, which publish no earnings per share.
    applicable: bool,
    periods: Vec<Period>,
    outlooks: Vec<Outlook>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparator: Option<Comparator>,
    /// Whether the answers received are kept.
    archive_enabled: bool,
    /// Day of the first figure Vigie kept of this company.
    #[serde(skip_serializing_if = "Option::is_none")]
    followed_since: Option<NaiveDate>,
    /// When the answer of the service was last received.
    #[serde(skip_serializing_if = "Option::is_none")]
    received_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    symbol: Option<String>,
}

/// What the dossier is built from, read in one go.
pub(crate) struct Known {
    pub applicable: bool,
    pub estimates: Vec<Estimate>,
    pub reported: Vec<Reported>,
    pub release_days: Vec<NaiveDate>,
    pub guidance: Vec<Guidance>,
    archive_enabled: bool,
    followed_since: Option<NaiveDate>,
    received_at: Option<i64>,
    symbol: Option<String>,
}

/// The observations kept, completed with those of the answer in the cache, which count
/// even when nothing is archived.
pub(crate) fn read_known(conn: &rusqlite::Connection, isin: &str) -> Result<Known, AppError> {
    let applicable = repo::instrument_get(conn, isin)?.is_none_or(|row| row.kind == "STOCK");
    let mut estimates = store::estimates(conn, isin)?;
    let mut reported = store::reported(conn, isin)?;
    let followed_since = estimates
        .iter()
        .map(|line| line.stamp)
        .chain(reported.iter().map(|line| line.stamp))
        .filter(|stamp| stamp.declared_at.is_none() && stamp.declared_day.is_none())
        .filter_map(|stamp| stamp.day())
        .min();
    let cached = repo::market_document(conn, isin, YAHOO, fundamentals::EARNINGS)?;
    let (mut received_at, mut symbol) = (None, None);
    if let Some((from, json, at)) = cached.filter(|_| applicable) {
        let (expected, published) = expectations::from_answer(isin, &from, &json, at);
        for line in expected {
            let kept = estimates.iter().any(|other| {
                other.origin == Origin::Feed
                    && (&other.symbol, other.period_end) == (&line.symbol, line.period_end)
                    && other.hash() == line.hash()
            });
            if !kept {
                estimates.push(line);
            }
        }
        for line in published {
            let kept = reported.iter().any(|other| {
                other.origin == Origin::Feed
                    && (&other.symbol, other.period_end) == (&line.symbol, line.period_end)
                    && other.hash() == line.hash()
            });
            if !kept {
                reported.push(line);
            }
        }
        (received_at, symbol) = (Some(at), Some(from));
    }
    let release_days = repo::document_get(conn, isin, STOCK_DETAILS)?
        .and_then(|(json, _)| serde_json::from_str::<StockDetails>(&json).ok())
        .map(|details| earnings::release_days(&details))
        .unwrap_or_default();
    Ok(Known {
        applicable,
        estimates,
        reported,
        release_days,
        guidance: store::guidance(conn, isin)?,
        archive_enabled: store::archive_enabled(conn)?,
        followed_since,
        received_at,
        symbol,
    })
}

/// The dossier of a company from the cache alone; the comparator is asked again in the
/// background.
#[tauri::command]
pub async fn expectations_get(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<DossierView, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let key = isin.clone();
    let known = state.db.call(move |conn| read_known(conn, &key)).await?;
    let mut closes = BTreeMap::new();
    let mut index = BTreeMap::new();
    let mut against = None;
    if let Some(series) = fiche::chart_series(&state.db, &isin)
        .await?
        .filter(|_| known.applicable)
    {
        let candles = state
            .market
            .cached(&series.source, &series.symbol, Interval::D1)
            .await?;
        closes = fiche::daily_closes(&candles);
        // The candle of today is not a close yet.
        closes.split_off(&today);
        let (source, symbol) = (series.source.clone(), series.symbol.clone());
        let currency = state
            .db
            .call(move |conn| repo::source_currency(conn, &source, &symbol))
            .await?;
        if let Some((symbol, label)) = comparator(&series.symbol, currency.as_deref()) {
            let candles = state.market.cached(YAHOO, symbol, Interval::D1).await?;
            index = fiche::daily_closes(&candles);
            index.split_off(&today);
            against = Some(Comparator { symbol, label });
            let market = Arc::clone(&state.market);
            let (app, isin, was_empty) = (app.clone(), isin.clone(), index.is_empty());
            tauri::async_runtime::spawn(async move {
                if market
                    .refresh(YAHOO, symbol, Interval::D1, false)
                    .await
                    .is_ok()
                    && was_empty
                {
                    events::events_updated(&app, isin);
                }
            });
        }
    }
    update_in_background(&app, isin, true);
    let periods = dossier::periods(&dossier::Input {
        estimates: &known.estimates,
        reported: &known.reported,
        release_days: &known.release_days,
        closes: &closes,
        comparator: &index,
        today,
    });
    Ok(DossierView {
        applicable: known.applicable,
        outlooks: dossier::outlooks(&known.guidance, &known.estimates),
        periods: if known.applicable {
            periods
        } else {
            Vec::new()
        },
        comparator: against,
        archive_enabled: known.archive_enabled,
        followed_since: known.followed_since,
        received_at: known.received_at,
        symbol: known.symbol,
    })
}

/// A figure typed by the user from a release or a consensus he read.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `estimate`, `personal` or `actual`.
    kind: String,
    period_end: NaiveDate,
    period_kind: PeriodKind,
    /// Day of the announcement.
    event_day: Option<NaiveDate>,
    /// Day the figure was known.
    known_on: NaiveDate,
    currency: Option<String>,
    basis: Basis,
    eps: Option<f64>,
    revenue: Option<f64>,
    gross_margin: Option<f64>,
    operating_margin: Option<f64>,
    free_cash_flow: Option<f64>,
    url: Option<String>,
    source: String,
}

fn checked_currency(currency: Option<String>) -> Result<Option<String>, AppError> {
    match currency.map(|text| text.trim().to_ascii_uppercase()) {
        None => Ok(None),
        Some(text) if text.is_empty() => Ok(None),
        Some(text) if text.len() == 3 && text.chars().all(|c| c.is_ascii_alphabetic()) => {
            Ok(Some(text))
        }
        Some(_) => Err(AppError::Invalid("Devise : trois lettres.".into())),
    }
}

fn checked_url(url: Option<String>) -> Result<Option<String>, AppError> {
    match url.map(|text| text.trim().to_owned()) {
        None => Ok(None),
        Some(text) if text.is_empty() => Ok(None),
        Some(text) if text.starts_with("https://") && text.len() <= 500 => Ok(Some(text)),
        Some(_) => Err(AppError::Invalid("Lien : une adresse https://".into())),
    }
}

/// Writes a typed figure; returns whether it says something new.
fn add(conn: &rusqlite::Connection, isin: &str, entry: Entry, now: i64) -> Result<bool, AppError> {
    let invalid = |text: &str| AppError::Invalid(text.into());
    let finite = |value: Option<f64>| value.is_none_or(|value| value.is_finite());
    let numbers = [
        entry.eps,
        entry.revenue,
        entry.gross_margin,
        entry.operating_margin,
        entry.free_cash_flow,
    ];
    if !numbers.iter().copied().all(finite) {
        return Err(invalid("Nombre incorrect."));
    }
    let today = paris_day(now).ok_or_else(|| invalid("Date incorrecte."))?;
    if entry.known_on > today {
        return Err(invalid("La date de connaissance est dans le futur."));
    }
    let source = entry.source.trim().to_owned();
    if source.is_empty() || source.len() > 100 {
        return Err(invalid("Indique d'où vient le chiffre."));
    }
    let currency = checked_currency(entry.currency)?;
    let url = checked_url(entry.url)?;
    let stamp = Stamp {
        observed_at: now,
        declared_at: None,
        declared_day: Some(entry.known_on),
    };
    match entry.kind.as_str() {
        kind @ ("estimate" | "personal") => {
            if entry.eps.is_none() && entry.revenue.is_none() {
                return Err(invalid("Un BPA ou un chiffre d'affaires est attendu."));
            }
            store::estimate_record(
                conn,
                isin,
                &Estimate {
                    source,
                    symbol: String::new(),
                    period_end: entry.period_end,
                    period_kind: entry.period_kind,
                    event_day: entry.event_day,
                    date_is_estimate: None,
                    stamp,
                    published_at: None,
                    currency,
                    basis: entry.basis,
                    eps: entry.eps,
                    revenue: entry.revenue,
                    origin: if kind == "personal" {
                        Origin::Personal
                    } else {
                        Origin::Manual
                    },
                },
            )
        }
        "actual" => {
            if numbers.iter().all(Option::is_none) {
                return Err(invalid("Au moins un chiffre publié est attendu."));
            }
            store::reported_record(
                conn,
                isin,
                &Reported {
                    source,
                    symbol: String::new(),
                    period_end: entry.period_end,
                    period_kind: entry.period_kind,
                    effective_day: entry.event_day,
                    stamp,
                    published_at: None,
                    currency,
                    basis: entry.basis,
                    eps: entry.eps,
                    revenue: entry.revenue,
                    eps_estimate_history: None,
                    revenue_estimate_history: None,
                    gross_margin: entry.gross_margin,
                    operating_margin: entry.operating_margin,
                    free_cash_flow: entry.free_cash_flow,
                    url,
                    origin: Origin::Manual,
                },
            )
        }
        _ => Err(invalid("Sorte de chiffre inconnue.")),
    }
}

#[tauri::command]
pub async fn expectations_add(
    state: State<'_, AppState>,
    isin: String,
    entry: Entry,
) -> Result<bool, AppError> {
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| add(conn, &isin, entry, now))
        .await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GivenOutlook {
    period_end: NaiveDate,
    period_kind: PeriodKind,
    metric: Metric,
    low: f64,
    high: f64,
    currency: Option<String>,
    basis: Basis,
    published_day: NaiveDate,
    url: Option<String>,
}

#[tauri::command]
pub async fn guidance_add(
    state: State<'_, AppState>,
    isin: String,
    outlook: GivenOutlook,
) -> Result<(), AppError> {
    if !(outlook.low.is_finite() && outlook.high.is_finite() && outlook.low <= outlook.high) {
        return Err(AppError::Invalid("La borne basse dépasse la haute.".into()));
    }
    let given = Guidance {
        id: 0,
        period_end: outlook.period_end,
        period_kind: outlook.period_kind,
        metric: outlook.metric,
        low: outlook.low,
        high: outlook.high,
        currency: checked_currency(outlook.currency)?,
        basis: outlook.basis,
        published_day: outlook.published_day,
        url: checked_url(outlook.url)?,
    };
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| store::guidance_add(conn, &isin, &given, now))
        .await
}

#[tauri::command]
pub async fn guidance_remove(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| store::guidance_remove(conn, id))
        .await
}

#[derive(Debug, Serialize)]
pub struct ArchiveState {
    enabled: bool,
    /// Observations taken from the cache when turning it on.
    added: u32,
    /// Answers whose symbol belongs to several instruments.
    excluded: u32,
}

#[tauri::command]
pub async fn expectations_archive(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ArchiveState, AppError> {
    state
        .db
        .call(move |conn| {
            repo::setting_set(
                conn,
                store::ARCHIVE_SETTING,
                if enabled { "1" } else { "0" },
            )?;
            let (added, excluded) = if enabled {
                store::archive_cache(conn)?
            } else {
                (0, 0)
            };
            Ok(ArchiveState {
                enabled,
                added,
                excluded,
            })
        })
        .await
}

#[tauri::command]
pub async fn expectations_archive_state(state: State<'_, AppState>) -> Result<bool, AppError> {
    state.db.call(|conn| store::archive_enabled(conn)).await
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RowState {
    New,
    Duplicate,
    Error,
}

#[derive(Debug, Serialize)]
pub struct ImportRow {
    line: usize,
    state: RowState,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    message: String,
}

#[derive(Debug, Serialize)]
pub struct ImportReport {
    rows: Vec<ImportRow>,
    added: usize,
    duplicates: usize,
    errors: usize,
    /// Whether anything was written.
    committed: bool,
}

/// Writes the lines in one transaction, kept only when `commit` is asked and no line is
/// wrong: the preview runs the very same code.
fn import(
    conn: &mut rusqlite::Connection,
    text: &str,
    commit: bool,
    now: i64,
) -> Result<ImportReport, AppError> {
    if text.len() > IMPORT_LIMIT {
        return Err(AppError::Invalid(
            "Fichier trop grand (1 Mo au plus).".into(),
        ));
    }
    let lines = expectations::read_import(text, now).map_err(AppError::Invalid)?;
    let tx = conn.transaction()?;
    let mut rows = Vec::new();
    for (number, line) in lines {
        let row = match line {
            Err(message) => ImportRow {
                line: number,
                state: RowState::Error,
                isin: None,
                message,
            },
            Ok(line) => {
                let (isin, added, what) = match &line {
                    Line::Estimate(isin, estimate) => (
                        isin,
                        store::estimate_record(&tx, isin, estimate)?,
                        format!("attendu, période au {}", estimate.period_end),
                    ),
                    Line::Reported(isin, reported) => (
                        isin,
                        store::reported_record(&tx, isin, reported)?,
                        format!("publié, période au {}", reported.period_end),
                    ),
                };
                ImportRow {
                    line: number,
                    state: if added {
                        RowState::New
                    } else {
                        RowState::Duplicate
                    },
                    isin: Some(isin.clone()),
                    message: what,
                }
            }
        };
        rows.push(row);
    }
    let count = |state: RowState| rows.iter().filter(|row| row.state == state).count();
    let (added, duplicates, errors) = (
        count(RowState::New),
        count(RowState::Duplicate),
        count(RowState::Error),
    );
    let committed = commit && errors == 0 && added > 0;
    if committed {
        tx.commit()?;
    }
    Ok(ImportReport {
        rows,
        added,
        duplicates,
        errors,
        committed,
    })
}

#[tauri::command]
pub async fn expectations_import(
    state: State<'_, AppState>,
    text: String,
    commit: bool,
) -> Result<ImportReport, AppError> {
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| import(conn, &text, commit, now))
        .await
}

/// Erases what is kept of the results of one instrument; the screen confirms first.
#[tauri::command]
pub async fn expectations_delete(
    state: State<'_, AppState>,
    isin: String,
) -> Result<usize, AppError> {
    state
        .db
        .call(move |conn| store::delete_dossier(conn, &isin))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const FILE: &str = include_str!("../../../docs/exemples/attentes.csv");

    #[tokio::test]
    async fn previews_without_writing_then_imports_once() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let now = 1_797_000_000;
            let preview = import(conn, FILE, false, now)?;
            assert_eq!((preview.added, preview.committed), (2, false));
            assert!(store::estimates(conn, "US0000000002")?.is_empty());
            assert!(import(conn, FILE, true, now)?.committed);
            let again = import(conn, FILE, true, now + 60)?;
            assert_eq!((again.added, again.duplicates), (0, 2));
            assert_eq!(store::estimates(conn, "US0000000002")?.len(), 1);
            // One wrong line and nothing at all is written.
            let wrong = format!(
                "{}\nUS0000000002;DEMO;2026-12-31;;2026-12-01;estimate;USD;adjusted;1.4;;demo\nx;y",
                expectations::IMPORT_HEADER
            );
            let refused = import(conn, &wrong, true, now)?;
            assert_eq!((refused.errors, refused.committed), (1, false));
            assert_eq!(store::estimates(conn, "US0000000002")?.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
