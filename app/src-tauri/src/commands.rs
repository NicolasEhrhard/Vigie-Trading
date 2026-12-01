//! Calls made by the screen.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use chrono::{Months, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::alerts;
use crate::db::repo::{self, AlertRow, AppErrorRow};
use crate::domain::classify::Kind;
use crate::domain::indicators;
use crate::domain::perf::{self, Holding, PeriodGain};
use crate::domain::positions::position;
use crate::error::AppError;
use crate::events;
use crate::market::candles::{self, Candle, Displayed, Interval};
use crate::state::AppState;
use crate::sync::{self, PriceBoard, Request};
use crate::tr::auth::AuthStatus;
use crate::tr::models::{self, SearchAnswer};
use crate::tr::topics;

const ERRORS_SHOWN: u32 = 20;
const SPARK_DAYS: u32 = 22;
const SEARCH_LIMIT: usize = 20;
const WATCHED_GROUP: &str = "WATCH";
const ALL_ACCOUNTS: &str = "ALL";
const WEEKLY_UNIT: &str = "1w";
const PERIOD_RANGE: std::ops::RangeInclusive<usize> = 2..=400;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum IndicatorKind {
    Sma,
    Ema,
    Boll,
    Rsi,
    Macd,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IndicatorSpec {
    id: String,
    kind: IndicatorKind,
    period: Option<usize>,
}

#[derive(Serialize)]
pub struct IndicatorLine {
    name: &'static str,
    values: indicators::Line,
}

#[derive(Serialize)]
pub struct IndicatorSeries {
    id: String,
    lines: Vec<IndicatorLine>,
}

#[derive(Serialize)]
pub struct ChartTrade {
    t: i64,
    side: &'static str,
    qty: f64,
    amount: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartData {
    candles: Vec<Candle>,
    indicators: Vec<IndicatorSeries>,
    trades: Vec<ChartTrade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pru: Option<f64>,
    available_days: i64,
}

#[derive(Serialize)]
pub struct TodayGain {
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pct: Option<f64>,
}

#[derive(Serialize)]
pub struct CurvePoint {
    day: NaiveDate,
    value: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionLine {
    isin: String,
    name: String,
    value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    gain_pct: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioSummary {
    total: f64,
    total_is_close: bool,
    today: TodayGain,
    periods: Vec<PeriodGain>,
    curve: Vec<CurvePoint>,
    positions: Vec<PositionLine>,
}

#[derive(Serialize)]
pub struct TradeLine {
    ts: i64,
    side: &'static str,
    qty: f64,
    amount: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    qty: f64,
    pru: f64,
    value: f64,
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    gain_pct: Option<f64>,
    gain_today: f64,
    dividends: f64,
    trades: Vec<TradeLine>,
}

/// What one account holds, or held, of one instrument.
pub(crate) struct Entry {
    pub(crate) account_kind: String,
    pub(crate) isin: String,
    pub(crate) name: String,
    /// Quantity given by Trade Republic.
    pub(crate) qty: f64,
    pub(crate) holding: Holding,
}

impl Entry {
    /// Live price, else the last close; the flag tells which.
    pub(crate) fn price(&self, prices: &PriceBoard) -> Option<(f64, bool)> {
        match prices.get(&self.isin) {
            Some(live) => Some((live.price, false)),
            None => self
                .holding
                .closes
                .values()
                .next_back()
                .map(|close| (*close, true)),
        }
    }

    pub(crate) fn value(&self, prices: &PriceBoard) -> f64 {
        self.price(prices)
            .map_or(0.0, |(price, _)| self.qty * price)
    }

    /// Cost of the shares held, from the operations.
    pub(crate) fn cost(&self) -> f64 {
        position(&self.holding.movements).pru * self.qty
    }
}

/// Every instrument held or traded, by account.
pub(crate) fn read_entries(conn: &mut Connection) -> Result<Vec<Entry>, AppError> {
    let kinds: HashMap<String, String> = repo::accounts(conn)?.into_iter().collect();
    let mut found: BTreeMap<(String, String), (Holding, f64)> = BTreeMap::new();
    for (account, isin, movement) in repo::movements(conn)? {
        let entry = found.entry((account, isin)).or_default();
        entry.0.movements.push(movement);
    }
    for row in repo::held(conn)? {
        found.entry((row.account_id, row.isin)).or_default().1 = row.qty;
    }
    let mut entries = Vec::new();
    for ((account, isin), (mut holding, qty)) in found {
        holding.closes = repo::closes(conn, &isin)?;
        entries.push(Entry {
            account_kind: kinds.get(&account).cloned().unwrap_or_default(),
            name: repo::instrument_get(conn, &isin)?.map_or_else(|| isin.clone(), |row| row.name),
            isin,
            qty,
            holding,
        });
    }
    Ok(entries)
}

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

fn side(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Buy => Some("BUY"),
        Kind::Sell => Some("SELL"),
        Kind::Dividend | Kind::Ignore => None,
    }
}

fn line(name: &'static str, values: indicators::Line) -> IndicatorLine {
    IndicatorLine { name, values }
}

fn compute(spec: &IndicatorSpec, closes: &[f64]) -> Result<IndicatorSeries, AppError> {
    let period = |default: usize| -> Result<usize, AppError> {
        let period = spec.period.unwrap_or(default);
        if PERIOD_RANGE.contains(&period) {
            Ok(period)
        } else {
            Err(AppError::Invalid(format!("invalid period: {period}")))
        }
    };
    let lines = match spec.kind {
        IndicatorKind::Sma => vec![line("value", indicators::sma(closes, period(20)?))],
        IndicatorKind::Ema => vec![line("value", indicators::ema(closes, period(20)?))],
        IndicatorKind::Boll => {
            let bands = indicators::bollinger(closes, period(20)?, 2.0);
            vec![
                line("upper", bands.upper),
                line("middle", bands.middle),
                line("lower", bands.lower),
            ]
        }
        IndicatorKind::Rsi => vec![line("value", indicators::rsi(closes, period(14)?))],
        IndicatorKind::Macd => {
            let result = indicators::macd(closes, 12, 26, 9);
            vec![
                line("macd", result.macd),
                line("signal", result.signal),
                line("histogram", result.histogram),
            ]
        }
    };
    Ok(IndicatorSeries {
        id: spec.id.clone(),
        lines,
    })
}

/// Candles of the chosen exchange, else of the main one. Answers from the cache and
/// completes it behind; `candles-updated` then tells the screen to ask again.
#[tauri::command]
pub async fn chart_data(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
    unit: String,
    indicators: Vec<IndicatorSpec>,
) -> Result<ChartData, AppError> {
    let weekly = unit == WEEKLY_UNIT;
    let interval = if weekly {
        Interval::D1
    } else {
        Interval::parse(&unit).ok_or_else(|| AppError::Invalid(format!("unknown unit: {unit}")))?
    };
    let key = isin.clone();
    let (series, entries) = state
        .db
        .call(move |conn| {
            let main = repo::sources(conn, &key)?
                .into_iter()
                .next()
                .map(|row| (row.source, row.symbol));
            let series = match repo::chart_choice(conn, &key)?.or(main) {
                Some((source, symbol)) => {
                    let currency = repo::source_currency(conn, &source, &symbol)?;
                    Some((source, symbol, currency))
                }
                None => None,
            };
            let mut entries = read_entries(conn)?;
            entries.retain(|entry| entry.isin == key);
            Ok((series, entries))
        })
        .await?;

    let mut trades: Vec<ChartTrade> = entries
        .iter()
        .flat_map(|entry| &entry.holding.movements)
        .filter_map(|m| {
            Some(ChartTrade {
                t: m.ts,
                side: side(m.kind)?,
                qty: m.shares,
                amount: m.amount,
            })
        })
        .collect();
    trades.sort_by_key(|trade| trade.t);

    let Some((source, symbol, mut currency)) = series else {
        state.displayed.send_replace(None);
        return Ok(ChartData {
            candles: Vec::new(),
            indicators: Vec::new(),
            trades,
            pru: None,
            available_days: 0,
        });
    };

    let mut stored = state.market.cached(&source, &symbol, interval).await?;
    if stored.is_empty() {
        // A failure is recorded by the request; the chart then stays empty.
        let _ = state
            .market
            .refresh(&source, &symbol, interval, false)
            .await;
        stored = state.market.cached(&source, &symbol, interval).await?;
        let (key_source, key_symbol) = (source.clone(), symbol.clone());
        currency = state
            .db
            .call(move |conn| repo::source_currency(conn, &key_source, &key_symbol))
            .await?;
    } else {
        let market = Arc::clone(&state.market);
        let (source, symbol) = (source.clone(), symbol.clone());
        let (isin, unit) = (isin.clone(), unit.clone());
        tauri::async_runtime::spawn(async move {
            if let Ok(true) = market.refresh(&source, &symbol, interval, false).await {
                events::candles_updated(&app, isin, unit);
            }
        });
    }
    state.displayed.send_if_modified(|current| {
        let next = Some(Displayed {
            isin,
            unit,
            source,
            symbol,
            interval,
        });
        let changed = *current != next;
        *current = next;
        changed
    });

    let candles = if weekly {
        candles::weekly(&stored)
    } else {
        stored
    };
    let closes: Vec<f64> = candles.iter().map(|candle| candle.c).collect();
    let indicators = indicators
        .iter()
        .map(|spec| compute(spec, &closes))
        .collect::<Result<Vec<_>, _>>()?;
    let available_days = match (candles.first(), candles.last()) {
        (Some(first), Some(last)) => (last.t - first.t) / 86_400 + 1,
        _ => 0,
    };
    let qty: f64 = entries.iter().map(|entry| entry.qty).sum();
    let cost: f64 = entries.iter().map(Entry::cost).sum();
    // The cost is in euros: it has no meaning on a chart in another currency.
    let pru = (currency.as_deref() == Some("EUR") && qty > 0.0 && cost > 0.0).then(|| cost / qty);
    Ok(ChartData {
        candles,
        indicators,
        trades,
        pru,
        available_days,
    })
}

#[tauri::command]
pub async fn portfolio_summary(
    state: State<'_, AppState>,
    scope: String,
) -> Result<PortfolioSummary, AppError> {
    let mut entries = state.db.call(read_entries).await?;
    if scope != ALL_ACCOUNTS {
        entries.retain(|entry| entry.account_kind == scope);
    }
    Ok(summarise(
        &entries,
        &state.prices,
        today(),
        Utc::now().timestamp(),
    ))
}

fn summarise(
    entries: &[Entry],
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> PortfolioSummary {
    let total: f64 = entries.iter().map(|entry| entry.value(prices)).sum();
    let total_is_close = entries
        .iter()
        .filter(|entry| entry.qty > 0.0)
        .any(|entry| entry.price(prices).is_none_or(|(_, is_close)| is_close));
    let holdings: Vec<Holding> = entries.iter().map(|entry| entry.holding.clone()).collect();
    let periods = perf::periods(&holdings, today, now, total);
    let today_gain = TodayGain {
        gain: periods[0].gain,
        pct: periods[0].pct,
    };

    let year_ago = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let mut curve: Vec<CurvePoint> = perf::trading_days(&holdings)
        .into_iter()
        .filter(|day| *day >= year_ago && *day < today)
        .map(|day| CurvePoint {
            day,
            value: perf::value_at(&holdings, day),
        })
        .collect();
    curve.push(CurvePoint {
        day: today,
        value: total,
    });

    // One line per instrument, even when two accounts hold it.
    let mut held: BTreeMap<&str, (&str, f64, f64)> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        let line = held.entry(&entry.isin).or_insert((&entry.name, 0.0, 0.0));
        line.1 += entry.value(prices);
        line.2 += entry.cost();
    }
    let mut positions: Vec<PositionLine> = held
        .into_iter()
        .map(|(isin, (name, value, cost))| PositionLine {
            isin: isin.to_owned(),
            name: name.to_owned(),
            value,
            gain_pct: (cost > 0.0).then(|| (value / cost - 1.0) * 100.0),
        })
        .collect();
    positions.sort_by(|a, b| b.value.total_cmp(&a.value));

    PortfolioSummary {
        total,
        total_is_close,
        today: today_gain,
        periods,
        curve,
        positions,
    }
}

/// `None` when the instrument was never held nor traded.
#[tauri::command]
pub async fn position_detail(
    state: State<'_, AppState>,
    isin: String,
) -> Result<Option<PositionDetail>, AppError> {
    let mut entries = state.db.call(read_entries).await?;
    entries.retain(|entry| entry.isin == isin);
    Ok(detail(
        &entries,
        &state.prices,
        today(),
        Utc::now().timestamp(),
    ))
}

fn detail(
    entries: &[Entry],
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> Option<PositionDetail> {
    if entries.is_empty() {
        return None;
    }
    let qty: f64 = entries.iter().map(|entry| entry.qty).sum();
    let value: f64 = entries.iter().map(|entry| entry.value(prices)).sum();
    let cost: f64 = entries.iter().map(Entry::cost).sum();
    let account = ["PEA", "CTO", "CRYPTO"]
        .into_iter()
        .find(|kind| {
            entries
                .iter()
                .any(|entry| entry.qty > 0.0 && entry.account_kind == *kind)
        })
        .map(str::to_owned);
    let holdings: Vec<Holding> = entries.iter().map(|entry| entry.holding.clone()).collect();
    let mut trades: Vec<TradeLine> = holdings
        .iter()
        .flat_map(|holding| &holding.movements)
        .filter_map(|m| {
            Some(TradeLine {
                ts: m.ts,
                side: side(m.kind)?,
                qty: m.shares,
                amount: m.amount,
            })
        })
        .collect();
    trades.sort_by_key(|trade| std::cmp::Reverse(trade.ts));
    Some(PositionDetail {
        account,
        qty,
        pru: if qty > 0.0 { cost / qty } else { 0.0 },
        value,
        gain: value - cost,
        gain_pct: (cost > 0.0).then(|| (value / cost - 1.0) * 100.0),
        gain_today: perf::periods(&holdings, today, now, value)[0].gain,
        dividends: holdings
            .iter()
            .map(|holding| position(&holding.movements).dividends)
            .sum(),
        trades,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchItem {
    isin: String,
    name: String,
    group: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    exchange_label: Option<String>,
    spark: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    day_change_pct: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    isin: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    exchange_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pea_eligible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_in: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    day_change_pct: Option<f64>,
}

#[derive(Serialize)]
pub struct SourceView {
    source: String,
    symbol: String,
    label: String,
    rank: i64,
}

#[derive(Serialize)]
pub struct ChosenSource {
    source: String,
    symbol: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentView {
    isin: String,
    name: String,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pea_eligible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_in: Option<String>,
    watched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    day_change_pct: Option<f64>,
    sources: Vec<SourceView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chosen: Option<ChosenSource>,
}

#[tauri::command]
pub async fn instrument_get(
    state: State<'_, AppState>,
    isin: String,
) -> Result<InstrumentView, AppError> {
    let known = {
        let isin = isin.clone();
        state
            .db
            .call(move |conn| repo::instrument_get(conn, &isin))
            .await?
    };
    // An instrument found by the search has no sheet yet.
    if known.is_none_or(|row| row.updated_at == 0) {
        if let Ok(channel) = state.channel() {
            if let Err(AppError::Invalid(message)) =
                sync::read_sheet(&channel, &state.db, &isin).await
            {
                state
                    .errors
                    .record_error("TRADE_REPUBLIC", "instrument", &message)
                    .await;
            }
        }
    }
    // A failure is recorded by the call; the instrument then shows without a chart.
    let _ = state.market.resolve(std::slice::from_ref(&isin)).await;
    state.request_sync(Request::Display(isin.clone()));
    instrument_view(&state, isin).await
}

#[tauri::command]
pub async fn chart_choose_source(
    state: State<'_, AppState>,
    isin: String,
    source: String,
    symbol: String,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| repo::chart_choice_set(conn, &isin, &source, &symbol))
        .await
}

#[tauri::command]
pub async fn chart_refresh_sources(
    state: State<'_, AppState>,
    isin: String,
) -> Result<InstrumentView, AppError> {
    {
        let isin = isin.clone();
        state
            .db
            .call(move |conn| repo::chart_choice_remove(conn, &isin))
            .await?;
    }
    let _ = state.market.resolve_again(&isin).await;
    instrument_view(&state, isin).await
}

async fn instrument_view(state: &AppState, isin: String) -> Result<InstrumentView, AppError> {
    let live = state.prices.get(&isin);
    state
        .db
        .call(move |conn| {
            let instrument = repo::instrument_get(conn, &isin)?
                .ok_or_else(|| AppError::Invalid(format!("unknown instrument: {isin}")))?;
            let held_in = repo::held(conn)?
                .into_iter()
                .find(|row| row.isin == isin)
                .map(|row| row.account_kind);
            let watched = repo::watchlist(conn)?.contains(&isin);
            let sources = repo::sources(conn, &isin)?
                .into_iter()
                .map(|row| SourceView {
                    source: row.source,
                    symbol: row.symbol,
                    label: row.label,
                    rank: row.rank,
                })
                .collect();
            let chosen = repo::chart_choice(conn, &isin)?
                .map(|(source, symbol)| ChosenSource { source, symbol });
            Ok(InstrumentView {
                name: instrument.name,
                kind: instrument.kind,
                pea_eligible: instrument.pea_eligible,
                held_in,
                watched,
                price: live.map(|live| live.price),
                day_change_pct: live.and_then(|live| live.day_change_pct()),
                sources,
                chosen,
                isin,
            })
        })
        .await
}

#[tauri::command]
pub async fn alerts_list(
    state: State<'_, AppState>,
    isin: String,
) -> Result<Vec<AlertRow>, AppError> {
    state
        .db
        .call(move |conn| repo::alerts_active(conn, &isin))
        .await
}

#[tauri::command]
pub async fn alert_add(
    state: State<'_, AppState>,
    isin: String,
    direction: String,
    price: f64,
) -> Result<(), AppError> {
    if !(direction == alerts::ABOVE || direction == alerts::BELOW) {
        return Err(AppError::Invalid(format!("unknown direction: {direction}")));
    }
    if !(price.is_finite() && price > 0.0) {
        return Err(AppError::Invalid(format!("invalid price: {price}")));
    }
    {
        let isin = isin.clone();
        let now = Utc::now().timestamp();
        state
            .db
            .call(move |conn| repo::alert_insert(conn, &isin, &direction, price, now))
            .await?;
    }
    state.request_sync(Request::AlertsChanged);
    state.check_alerts_now(&isin).await;
    Ok(())
}

#[tauri::command]
pub async fn alert_remove(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| repo::alert_delete(conn, id))
        .await?;
    state.request_sync(Request::AlertsChanged);
    Ok(())
}

/// Held instruments by account, then the watched ones that are not held.
#[tauri::command]
pub async fn watchlist_get(state: State<'_, AppState>) -> Result<Vec<WatchItem>, AppError> {
    let mut items = state
        .db
        .call(|conn| {
            let held = repo::held(conn)?;
            let mut lines: Vec<(String, String)> = held
                .iter()
                .map(|row| (row.isin.clone(), row.account_kind.clone()))
                .collect();
            for isin in repo::watchlist(conn)? {
                if !held.iter().any(|row| row.isin == isin) {
                    lines.push((isin, WATCHED_GROUP.to_owned()));
                }
            }
            lines
                .into_iter()
                .map(|(isin, group)| {
                    let instrument = repo::instrument_get(conn, &isin)?;
                    let label = repo::main_source_label(conn, &isin)?;
                    let is_crypto = instrument.as_ref().is_some_and(|i| i.kind == "CRYPTO");
                    Ok(WatchItem {
                        name: instrument.map_or_else(|| isin.clone(), |i| i.name),
                        exchange_label: label.map(|label| {
                            if is_crypto {
                                "Crypto".to_owned()
                            } else {
                                label
                            }
                        }),
                        spark: repo::spark(conn, &isin, SPARK_DAYS)?,
                        isin,
                        group,
                        price: None,
                        day_change_pct: None,
                    })
                })
                .collect::<Result<Vec<_>, AppError>>()
        })
        .await?;
    for item in &mut items {
        if let Some(live) = state.prices.get(&item.isin) {
            item.price = Some(live.price);
            item.day_change_pct = live.day_change_pct();
        }
    }
    Ok(items)
}

#[tauri::command]
pub async fn watchlist_add(state: State<'_, AppState>, isin: String) -> Result<(), AppError> {
    let channel = state.channel()?;
    topics::add_to_watchlist(&channel, &isin).await?;
    state.request_sync(Request::WatchlistChanged);
    Ok(())
}

#[tauri::command]
pub async fn watchlist_remove(state: State<'_, AppState>, isin: String) -> Result<(), AppError> {
    let channel = state.channel()?;
    topics::remove_from_watchlist(&channel, &isin).await?;
    state.request_sync(Request::WatchlistChanged);
    Ok(())
}

/// Only the instruments returned by the Trade Republic search.
#[tauri::command]
pub async fn search(state: State<'_, AppState>, query: String) -> Result<Vec<SearchHit>, AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let channel = state.channel()?;
    let answer = topics::neon_search(&channel, query).await?;
    let answer: SearchAnswer = match models::read(answer) {
        Ok(answer) => answer,
        Err(error) => {
            state
                .errors
                .record_error("TRADE_REPUBLIC", "neonSearch", &error.to_string())
                .await;
            return Err(error);
        }
    };
    let mut hits = state
        .db
        .call(move |conn| {
            let held = repo::held(conn)?;
            answer
                .results
                .into_iter()
                .take(SEARCH_LIMIT)
                .map(|result| {
                    let instrument = repo::instrument_get(conn, &result.isin)?;
                    Ok(SearchHit {
                        exchange_label: repo::main_source_label(conn, &result.isin)?,
                        pea_eligible: instrument.and_then(|i| i.pea_eligible),
                        held_in: held
                            .iter()
                            .find(|row| row.isin == result.isin)
                            .map(|row| row.account_kind.clone()),
                        isin: result.isin,
                        name: result.name,
                        price: None,
                        day_change_pct: None,
                    })
                })
                .collect::<Result<Vec<_>, AppError>>()
        })
        .await?;
    for hit in &mut hits {
        if let Some(live) = state.prices.get(&hit.isin) {
            hit.price = Some(live.price);
            hit.day_change_pct = live.day_change_pct();
        }
    }
    Ok(hits)
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> AuthStatus {
    state.session.status()
}

/// The error is a code that the screen translates.
#[tauri::command]
pub async fn auth_login(
    state: State<'_, AppState>,
    phone: String,
    pin: String,
) -> Result<(), String> {
    state.session.login(&phone, &pin).await
}

#[tauri::command]
pub async fn auth_submit_code(state: State<'_, AppState>, code: String) -> Result<(), String> {
    state.session.submit_code(&code).await
}

#[tauri::command]
pub async fn auth_logout(state: State<'_, AppState>) -> Result<(), AppError> {
    state.session.logout()
}

#[tauri::command]
pub async fn settings_get(
    state: State<'_, AppState>,
    key: String,
) -> Result<Option<String>, AppError> {
    state
        .db
        .call(move |conn| repo::setting_get(conn, &key))
        .await
}

#[tauri::command]
pub async fn settings_set(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| repo::setting_set(conn, &key, &value))
        .await
}

#[tauri::command]
pub async fn errors_recent(state: State<'_, AppState>) -> Result<Vec<AppErrorRow>, AppError> {
    state
        .db
        .call(|conn| repo::app_errors_recent(conn, ERRORS_SHOWN))
        .await
}
