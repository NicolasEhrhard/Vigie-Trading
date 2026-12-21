//! Results and dividends of an instrument: `chart_events` (PLAN-4 § 5.3); the agenda and
//! « Pourquoi ça bouge ? » (§ 5.5).

use std::collections::{BTreeMap, HashSet};
use std::sync::PoisonError;

use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::dossier;
use crate::domain::earnings::{self, CalendarEntry, CalendarKind, ChartEvents};
use crate::error::AppError;
use crate::events;
use crate::market::candles::Interval;
use crate::market::{fundamentals, Market, YAHOO};
use crate::state::AppState;
use crate::tr::models::StockDetails;
use crate::tr::topics;
use crate::views::actualites;
use crate::views::attentes;
use crate::views::fiche::{self, DETAILS_MAX_AGE, STOCK_DETAILS};

/// How far ahead the agenda looks.
const AGENDA_DAYS: u64 = 30;
/// The headlines of « Pourquoi ? »: so many, and so recent.
const WHY_HEADLINES: usize = 5;
const WHY_SINCE: i64 = 48 * 3600;

#[derive(Debug, PartialEq, Serialize)]
pub struct AgendaLine {
    pub(crate) day: NaiveDate,
    pub(crate) isin: String,
    pub(crate) name: String,
    pub(crate) kind: CalendarKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
}

/// An instrument and what is known of its dates.
struct Dated {
    isin: String,
    name: String,
    company: bool,
    calendar: Vec<CalendarEntry>,
}

/// The calendar of one instrument, from the cache only; nothing for a crypto-currency.
fn read_dated(
    conn: &rusqlite::Connection,
    isin: &str,
    today: NaiveDate,
) -> Result<Option<Dated>, AppError> {
    let Some(instrument) = repo::instrument_get(conn, isin)? else {
        return Ok(None);
    };
    if instrument.kind == "CRYPTO" {
        return Ok(None);
    }
    let company = instrument.kind == "STOCK";
    let details: StockDetails = repo::document_get(conn, isin, STOCK_DETAILS)?
        .and_then(|(json, _)| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let yahoo = repo::market_document(conn, isin, YAHOO, fundamentals::EARNINGS)?
        .filter(|_| company)
        .map(|(_, json, _)| json);
    Ok(Some(Dated {
        isin: isin.to_owned(),
        name: instrument.name,
        company,
        calendar: earnings::calendar(&details, yahoo.as_deref(), today),
    }))
}

/// The instruments of the agenda: those held in `scope`, then, for all accounts, those
/// watched.
pub(crate) fn agenda_isins(
    conn: &rusqlite::Connection,
    whose: &Whose,
    scope: &str,
) -> Result<Vec<String>, AppError> {
    let mut isins: Vec<String> = repo::held(conn, whose)?
        .into_iter()
        .filter(|row| scope == "ALL" || row.account_kind == scope)
        .map(|row| row.isin)
        .collect();
    if scope == "ALL" {
        isins.extend(repo::watched(conn, whose)?);
    }
    let mut seen = HashSet::new();
    isins.retain(|isin| seen.insert(isin.clone()));
    Ok(isins)
}

/// The lines of the next 30 days, by date; held instruments first within a day.
fn agenda_lines(instruments: &[Dated], today: NaiveDate) -> Vec<AgendaLine> {
    let last = today
        .checked_add_days(Days::new(AGENDA_DAYS))
        .unwrap_or(today);
    let mut lines: Vec<AgendaLine> = instruments
        .iter()
        .flat_map(|instrument| {
            instrument
                .calendar
                .iter()
                .filter(|entry| entry.day >= today && entry.day <= last)
                .map(|entry| AgendaLine {
                    day: entry.day,
                    isin: instrument.isin.clone(),
                    name: instrument.name.clone(),
                    kind: entry.kind,
                    amount: entry.amount,
                    currency: entry.currency.clone(),
                })
        })
        .collect();
    // The sort keeps the order of the instruments within a day.
    lines.sort_by_key(|line| line.day);
    lines
}

impl AgendaLine {
    pub(crate) fn label(&self) -> &'static str {
        match self.kind {
            CalendarKind::Earnings => "publication des résultats",
            CalendarKind::DividendEx => "détachement du dividende",
            CalendarKind::DividendPay => "paiement du dividende",
            CalendarKind::Agm => "assemblée générale",
        }
    }
}

/// The agenda from the cache alone.
pub(crate) fn upcoming(
    conn: &rusqlite::Connection,
    whose: &Whose,
    scope: &str,
    today: NaiveDate,
) -> Result<Vec<AgendaLine>, AppError> {
    let mut found = Vec::new();
    for isin in agenda_isins(conn, whose, scope)? {
        found.extend(read_dated(conn, &isin, today)?);
    }
    Ok(agenda_lines(&found, today))
}

/// What is coming for the instruments held and watched. Old detailed sheets are then asked
/// again, and the screen is told of those that changed.
#[tauri::command]
pub async fn agenda(
    app: AppHandle,
    state: State<'_, AppState>,
    connection: String,
    scope: String,
) -> Result<Vec<AgendaLine>, AppError> {
    let whose = Whose::Of(connection);
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let instruments = state
        .db
        .call(move |conn| {
            let mut found = Vec::new();
            for isin in agenda_isins(conn, &whose, &scope)? {
                found.extend(read_dated(conn, &isin, today)?);
            }
            Ok(found)
        })
        .await?;
    let lines = agenda_lines(&instruments, today);
    let companies: Vec<String> = instruments
        .into_iter()
        .filter(|instrument| instrument.company)
        .map(|instrument| instrument.isin)
        .collect();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        for isin in companies {
            if update_dates(&state, &isin).await {
                events::events_updated(&app, isin);
            }
        }
    });
    Ok(lines)
}

#[derive(Debug, Serialize)]
pub struct WhyHeadline {
    ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    title: String,
    url: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct NearEvent {
    kind: CalendarKind,
    /// -1 the day before, 0 today, 1 the day after.
    offset: i64,
}

/// The day of the stock next to the day of its index, both in the same currency.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketMove {
    label: &'static str,
    day: NaiveDate,
    stock_pct: f64,
    market_pct: f64,
}

/// The publication close to today, as its dossier tells it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearResult {
    period_end: NaiveDate,
    label: String,
    day: NaiveDate,
    published: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    eps_surprise_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revenue_surprise_pct: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhyMoving {
    news_enabled: bool,
    news: Vec<WhyHeadline>,
    events: Vec<NearEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    market: Option<MarketMove>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<NearResult>,
}

/// The move of the last day both series have, from their previous day of the same date.
fn market_move(
    label: &'static str,
    stock: &BTreeMap<NaiveDate, f64>,
    index: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> Option<MarketMove> {
    let mut days = stock.range(..=today).rev();
    let (&day, &now) = days.next()?;
    let (&before, &then) = days.next()?;
    // A move of another week would not explain the one of today.
    if (today - day).num_days() > 4 || then <= 0.0 {
        return None;
    }
    let (from, to) = (*index.get(&before)?, *index.get(&day)?);
    (from > 0.0).then(|| MarketMove {
        label,
        day,
        stock_pct: (now / then - 1.0) * 100.0,
        market_pct: (to / from - 1.0) * 100.0,
    })
}

/// A publication of the last days or of tomorrow.
fn near_result(periods: &[dossier::Period], today: NaiveDate) -> Option<NearResult> {
    periods.iter().find_map(|period| {
        let day = period.announcement_day?;
        if !(-1..=5).contains(&(today - day).num_days()) {
            return None;
        }
        let surprise = |metric| {
            period
                .rows
                .iter()
                .find(|row| row.metric == metric)
                .and_then(|row| row.surprise_pct)
        };
        Some(NearResult {
            period_end: period.period_end,
            label: period.label.clone(),
            day,
            published: period.status == dossier::Status::Published,
            eps_surprise_pct: surprise(dossier::Metric::Eps),
            revenue_surprise_pct: surprise(dossier::Metric::Revenue),
        })
    })
}

/// Results, detached dividends and meetings of yesterday, today and tomorrow.
fn near_events(calendar: &[CalendarEntry], today: NaiveDate) -> Vec<NearEvent> {
    let mut near: Vec<NearEvent> = calendar
        .iter()
        .filter(|entry| entry.kind != CalendarKind::DividendPay)
        .map(|entry| NearEvent {
            kind: entry.kind,
            offset: (entry.day - today).num_days(),
        })
        .filter(|event| event.offset.abs() <= 1)
        .collect();
    near.dedup();
    near
}

/// What may explain the move of the day of an instrument.
#[tauri::command]
pub async fn why_moving(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<WhyMoving, AppError> {
    let now = Utc::now();
    let today = now.with_timezone(&Paris).date_naive();
    let key = isin.clone();
    let (news_enabled, dated) = state
        .db
        .call(move |conn| Ok((actualites::enabled(conn)?, read_dated(conn, &key, today)?)))
        .await?;
    // The kept headlines; old ones are asked again as for the sheet.
    let mut headlines = actualites::instrument_headlines(&app, &state, &isin)
        .await?
        .unwrap_or_default();
    headlines.retain(|headline| now.timestamp() - headline.ts <= WHY_SINCE);
    headlines.sort_by_key(|headline| std::cmp::Reverse(headline.ts));
    headlines.truncate(WHY_HEADLINES);
    let (market, result) = context(&state, &isin, today).await?;
    update_in_background(&app, isin, true);
    Ok(WhyMoving {
        market,
        result,
        news_enabled,
        news: headlines
            .into_iter()
            .map(|headline| WhyHeadline {
                ts: headline.ts,
                source: headline.source,
                title: headline.title,
                url: headline.url,
            })
            .collect(),
        events: dated.map_or_else(Vec::new, |dated| near_events(&dated.calendar, today)),
    })
}

/// The market and the results around the move of today, from the cache only.
async fn context(
    state: &AppState,
    isin: &str,
    today: NaiveDate,
) -> Result<(Option<MarketMove>, Option<NearResult>), AppError> {
    let key = isin.to_owned();
    let known = state
        .db
        .call(move |conn| attentes::read_known(conn, &key))
        .await?;
    let result = known.applicable.then(|| {
        near_result(
            &dossier::periods(&dossier::Input {
                estimates: &known.estimates,
                reported: &known.reported,
                release_days: &known.release_days,
                closes: &BTreeMap::new(),
                comparator: &BTreeMap::new(),
                today,
            }),
            today,
        )
    });
    let mut market = None;
    if let Some(series) = fiche::chart_series(&state.db, isin).await? {
        let (source, symbol) = (series.source.clone(), series.symbol.clone());
        let currency = state
            .db
            .call(move |conn| repo::source_currency(conn, &source, &symbol))
            .await?;
        if let Some((index, label)) = attentes::comparator(&series.symbol, currency.as_deref()) {
            let stock = state
                .market
                .cached(&series.source, &series.symbol, Interval::D1)
                .await?;
            let index_candles = state.market.cached(YAHOO, index, Interval::D1).await?;
            market = market_move(
                label,
                &fiche::daily_closes(&stock),
                &fiche::daily_closes(&index_candles),
                today,
            );
        }
    }
    Ok((market, result.flatten()))
}

/// The events of an instrument, read from the cache only; shared by the screen and by Claude.
pub(crate) async fn read_events(
    db: &Db,
    market: &Market,
    isin: &str,
    today: NaiveDate,
) -> Result<ChartEvents, AppError> {
    let key = isin.to_owned();
    let (kind, details, yahoo) = db
        .call(move |conn| {
            let kind = repo::instrument_get(conn, &key)?.map(|row| row.kind);
            let details = repo::document_get(conn, &key, STOCK_DETAILS)?;
            let yahoo = repo::market_document(conn, &key, YAHOO, fundamentals::EARNINGS)?;
            Ok((kind, details, yahoo))
        })
        .await?;
    if kind.as_deref() == Some("CRYPTO") {
        return Ok(ChartEvents::default());
    }
    let details: StockDetails = details
        .and_then(|(json, _)| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let yahoo = yahoo
        .filter(|_| kind.as_deref() == Some("STOCK"))
        .map(|(_, json, _)| json);
    let mut closes = match fiche::chart_series(db, isin).await? {
        Some(series) => fiche::daily_closes(
            &market
                .cached(&series.source, &series.symbol, Interval::D1)
                .await?,
        ),
        None => BTreeMap::new(),
    };
    // The candle of today is not a close yet.
    closes.split_off(&today);
    let mut events = earnings::chart_events(&details, yahoo.as_deref(), &closes, today);
    let key = isin.to_owned();
    let known = db
        .call(move |conn| attentes::read_known(conn, &key))
        .await?;
    if known.applicable {
        let periods = dossier::periods(&dossier::Input {
            estimates: &known.estimates,
            reported: &known.reported,
            release_days: &known.release_days,
            closes: &closes,
            comparator: &BTreeMap::new(),
            today,
        });
        earnings::apply_dossier(&mut events.earnings, &periods);
    }
    Ok(events)
}

#[tauri::command]
pub async fn chart_events(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<ChartEvents, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let events = read_events(&state.db, &state.market, &isin, today).await?;
    update_in_background(&app, isin, true);
    Ok(events)
}

/// Asks again for what is old about an instrument, and tells the screen when it changed.
/// `with_dates` also reads the detailed sheet of Trade Republic, which gives the dates.
pub(crate) fn update_in_background(app: &AppHandle, isin: String, with_dates: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut changed = with_dates && update_dates(&state, &isin).await;
        match state.market.update_fundamentals(&isin).await {
            Ok(updated) => changed |= updated,
            Err(error) => {
                state
                    .errors
                    .record_error("APP", "chart_events", &error.to_string())
                    .await;
            }
        }
        if changed {
            events::events_updated(&app, isin);
        }
    });
}

/// Reads the detailed sheet of a company again when it is older than a day.
pub(crate) async fn update_dates(state: &AppState, isin: &str) -> bool {
    let key = isin.to_owned();
    let old = state
        .db
        .call(move |conn| {
            let company = repo::instrument_get(conn, &key)?.is_some_and(|row| row.kind == "STOCK");
            let read_at = repo::document_get(conn, &key, STOCK_DETAILS)?.map(|(_, at)| at);
            let now = Utc::now().timestamp();
            Ok(company && read_at.is_none_or(|at| now - at > DETAILS_MAX_AGE))
        })
        .await
        .unwrap_or(false);
    if !old {
        return false;
    }
    let Ok(channel) = state.channel() else {
        return false;
    };
    // Apart from the key of the sheet, whose news would otherwise be skipped.
    let running = format!("events:{isin}");
    let inserted = state
        .sheet_refreshing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(running.clone());
    if !inserted {
        return false;
    }
    let mut changed = false;
    // A refusal is recorded by the channel.
    if let Ok(answer) = topics::stock_details(&channel, isin).await {
        changed = fiche::save_answer(state, isin, STOCK_DETAILS, answer).await;
    }
    state
        .sheet_refreshing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&running);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::SourceRow;
    use crate::error::ErrorLog;
    use crate::market::candles::Candle;

    const ISIN: &str = "US88160R1014";

    #[tokio::test]
    async fn gives_the_results_of_the_samples_loaded_in_a_database() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let at = |day: &str| {
            chrono::DateTime::parse_from_rfc3339(&format!("{day}T20:00:00Z"))
                .unwrap()
                .timestamp()
        };
        let candles: Vec<Candle> = [("2026-10-20", 200.0), ("2026-10-22", 190.0)]
            .into_iter()
            .map(|(day, c)| Candle {
                t: at(day),
                o: c,
                h: c,
                l: c,
                c,
                v: 0.0,
            })
            .collect();
        db.call(move |conn| {
            repo::instrument_seed(conn, ISIN, "Tesla", "STOCK")?;
            repo::sources_replace(
                conn,
                ISIN,
                &[SourceRow {
                    source: YAHOO.into(),
                    symbol: "TSLA".into(),
                    exch_code: Some("US".into()),
                    label: "Bourses américaines".into(),
                    currency: Some("USD".into()),
                    rank: 0,
                }],
            )?;
            repo::candles_store(conn, YAHOO, "TSLA", "1d", None, &candles, None, 1)?;
            repo::document_save(
                conn,
                ISIN,
                STOCK_DETAILS,
                include_str!("../../../docs/tr-samples/stockDetails-us.json"),
                1,
            )?;
            repo::market_document_save(
                conn,
                YAHOO,
                "TSLA",
                fundamentals::EARNINGS,
                include_str!("../../../docs/yahoo-samples/quoteSummary-TSLA.json"),
                1,
            )
        })
        .await
        .unwrap();
        let market = Market::new(db.clone(), ErrorLog::new(db.clone(), || {})).unwrap();
        let today = "2026-12-03".parse().unwrap();

        let events = read_events(&db, &market, ISIN, today).await.unwrap();

        let figured: Vec<_> = events
            .earnings
            .iter()
            .filter(|event| event.eps.is_some())
            .collect();
        assert_eq!(figured.len(), 4);
        assert!(figured
            .iter()
            .all(|event| event.eps_estimate.is_some() && event.eps_surprise_pct.is_some()));
        let third = figured[3];
        assert_eq!(third.day.to_string(), "2026-10-21");
        assert!((third.reaction_pct.unwrap() + 5.0).abs() < 1e-9);
        // What the screen receives.
        let sent = serde_json::to_value(&events).unwrap();
        assert!(sent["earnings"][0]["day"].is_string());
        let last = serde_json::to_value(third).unwrap();
        for name in ["epsEstimate", "epsSurprisePct", "periodEnd", "reactionPct"] {
            assert!(!last[name].is_null(), "{name}");
        }

        // Nothing for a crypto-currency.
        db.call(|conn| repo::instrument_seed(conn, "XF000BTC0017", "Bitcoin", "CRYPTO"))
            .await
            .unwrap();
        let none = read_events(&db, &market, "XF000BTC0017", today)
            .await
            .unwrap();
        assert_eq!(none, ChartEvents::default());
    }

    #[tokio::test]
    async fn lists_the_next_thirty_days_by_date() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            repo::instrument_seed(conn, ISIN, "Tesla", "STOCK")?;
            repo::instrument_seed(conn, "FR0000120271", "TotalEnergies", "STOCK")?;
            repo::instrument_seed(conn, "XF000BTC0017", "Bitcoin", "CRYPTO")?;
            repo::document_save(
                conn,
                ISIN,
                STOCK_DETAILS,
                include_str!("../../../docs/tr-samples/stockDetails-us.json"),
                1,
            )?;
            repo::document_save(
                conn,
                "FR0000120271",
                STOCK_DETAILS,
                include_str!("../../../docs/tr-samples/stockDetails-fr.json"),
                1,
            )?;
            repo::watchlist_replace(
                conn,
                &[
                    ISIN.to_owned(),
                    "FR0000120271".to_owned(),
                    "XF000BTC0017".to_owned(),
                ],
            )
        })
        .await
        .unwrap();
        let today: NaiveDate = "2026-12-03".parse().unwrap();
        let found = db
            .call(move |conn| {
                let mut found = Vec::new();
                for isin in agenda_isins(conn, &Whose::Every, "ALL")? {
                    found.extend(read_dated(conn, &isin, today)?);
                }
                assert!(agenda_isins(conn, &Whose::Every, "PEA")?.is_empty());
                Ok(found)
            })
            .await
            .unwrap();
        // Nothing for the crypto-currency.
        assert_eq!(found.len(), 2);

        let lines = agenda_lines(&found, today);
        let told: Vec<(String, &str, CalendarKind)> = lines
            .iter()
            .map(|line| (line.day.to_string(), line.name.as_str(), line.kind))
            .collect();
        assert_eq!(
            told,
            [
                ("2026-12-03".to_owned(), "Tesla", CalendarKind::Agm),
                (
                    "2026-12-31".to_owned(),
                    "TotalEnergies",
                    CalendarKind::DividendEx
                ),
            ]
        );
        assert_eq!(lines[1].amount, Some(0.9));

        // A few days later the payment comes into sight.
        let later: NaiveDate = "2026-12-10".parse().unwrap();
        assert!(agenda_lines(&found, later)
            .iter()
            .any(|line| line.kind == CalendarKind::DividendPay
                && line.day.to_string() == "2027-01-05"));
        // Yesterday, today and tomorrow only.
        assert_eq!(
            near_events(&found[0].calendar, "2026-12-04".parse().unwrap()),
            [NearEvent {
                kind: CalendarKind::Agm,
                offset: -1
            }]
        );
        assert!(near_events(&found[0].calendar, "2026-12-05".parse().unwrap()).is_empty());
    }
}
