//! Calls made by the screen.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{Months, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::alerts::Rule;
use crate::db::repo::{self, AppErrorRow};
use crate::domain::classify::Kind;
use crate::domain::indicators;
use crate::domain::perf::{self, Holding, PeriodGain};
use crate::domain::positions::position;
use crate::error::AppError;
use crate::events;
use crate::market::candles::{self, Candle, Displayed, Interval};
use crate::state::AppState;
use crate::sync::{self, LivePrice, PriceBoard, Request};
use crate::tr::auth::AuthStatus;
use crate::tr::models::{self, PriceHistory, SearchAnswer};
use crate::tr::topics;
use crate::tray;
use crate::views::evenements;
use crate::views::fiche::chart_series;

const ERRORS_SHOWN: u32 = 20;
const SEARCH_LIMIT: usize = 20;
const WATCHED_GROUP: &str = "WATCH";
const ALL_ACCOUNTS: &str = "ALL";
const WEEKLY_UNIT: &str = "1w";
const PERIOD_RANGE: std::ops::RangeInclusive<usize> = 2..=400;
/// Smoothing of the stochastic: 1 keeps the raw line.
const SMOOTHING_RANGE: std::ops::RangeInclusive<usize> = 1..=100;
const BOLLINGER_WIDTH: std::ops::RangeInclusive<f64> = 0.5..=5.0;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum IndicatorKind {
    Sma,
    Ema,
    Boll,
    Rsi,
    Macd,
    Stoch,
    Atr,
}

/// `period` is the main length of the indicator; `params` holds the other settings, in
/// the order of the chart's editor: Bollinger [width], MACD [slow, signal],
/// stochastic [smoothing of %K, smoothing of %D].
#[derive(Debug, Clone, Deserialize)]
pub struct IndicatorSpec {
    id: String,
    kind: IndicatorKind,
    period: Option<usize>,
    #[serde(default)]
    params: Vec<f64>,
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
    /// The cost was brought to the currency of the chart (it is in euros otherwise).
    pru_converted: bool,
    available_days: i64,
    /// Currency of the prices, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
}

#[derive(Serialize)]
pub struct TodayGain {
    pub(crate) gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pct: Option<f64>,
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

/// Gain of the day of what one account holds, or held today, of one instrument.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayLine {
    isin: String,
    name: String,
    account: String,
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pct: Option<f64>,
    /// How much the price itself moved today, for « Pourquoi ? ».
    #[serde(skip_serializing_if = "Option::is_none")]
    day_change_pct: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioSummary {
    total: f64,
    total_is_close: bool,
    pub(crate) today: TodayGain,
    /// The gain of the day line by line; the lines add up to `today`.
    today_lines: Vec<DayLine>,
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

    /// The holding as gains up to now need it: with the distance there is now between the
    /// value of a share and the side its closes follow.
    pub(crate) fn holding_now(&self, prices: &PriceBoard) -> Holding {
        Holding {
            spread: prices
                .get(&self.isin)
                .map_or(0.0, |live| live.price - live.last),
            ..self.holding.clone()
        }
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

pub(crate) fn today() -> NaiveDate {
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

/// A whole setting taken from `params`, else its default, within `range`.
fn whole(
    spec: &IndicatorSpec,
    index: usize,
    default: usize,
    range: &std::ops::RangeInclusive<usize>,
) -> Result<usize, AppError> {
    let Some(&raw) = spec.params.get(index) else {
        return Ok(default);
    };
    let value = raw as usize;
    if raw.fract() == 0.0 && range.contains(&value) {
        Ok(value)
    } else {
        Err(AppError::Invalid(format!("invalid setting: {raw}")))
    }
}

fn compute(spec: &IndicatorSpec, candles: &[Candle]) -> Result<IndicatorSeries, AppError> {
    let closes: Vec<f64> = candles.iter().map(|candle| candle.c).collect();
    let closes = closes.as_slice();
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
            let width = spec.params.first().copied().unwrap_or(2.0);
            if !BOLLINGER_WIDTH.contains(&width) {
                return Err(AppError::Invalid(format!("invalid width: {width}")));
            }
            let bands = indicators::bollinger(closes, period(20)?, width);
            vec![
                line("upper", bands.upper),
                line("middle", bands.middle),
                line("lower", bands.lower),
            ]
        }
        IndicatorKind::Rsi => vec![line("value", indicators::rsi(closes, period(14)?))],
        IndicatorKind::Macd => {
            let (fast, slow) = (period(12)?, whole(spec, 0, 26, &PERIOD_RANGE)?);
            if fast >= slow {
                return Err(AppError::Invalid(format!(
                    "the fast average ({fast}) must be shorter than the slow one ({slow})"
                )));
            }
            let signal = whole(spec, 1, 9, &PERIOD_RANGE)?;
            let result = indicators::macd(closes, fast, slow, signal);
            vec![
                line("macd", result.macd),
                line("signal", result.signal),
                line("histogram", result.histogram),
            ]
        }
        IndicatorKind::Stoch => {
            let highs: Vec<f64> = candles.iter().map(|candle| candle.h).collect();
            let lows: Vec<f64> = candles.iter().map(|candle| candle.l).collect();
            let result = indicators::stochastic(
                &highs,
                &lows,
                closes,
                period(14)?,
                whole(spec, 0, 3, &SMOOTHING_RANGE)?,
                whole(spec, 1, 3, &SMOOTHING_RANGE)?,
            );
            vec![line("k", result.k), line("d", result.d)]
        }
        IndicatorKind::Atr => {
            let highs: Vec<f64> = candles.iter().map(|candle| candle.h).collect();
            let lows: Vec<f64> = candles.iter().map(|candle| candle.l).collect();
            vec![line(
                "value",
                indicators::atr(&highs, &lows, closes, period(14)?),
            )]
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
            pru_converted: false,
            available_days: 0,
            currency: None,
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
    let indicators = indicators
        .iter()
        .map(|spec| compute(spec, &candles))
        .collect::<Result<Vec<_>, _>>()?;
    let available_days = match (candles.first(), candles.last()) {
        (Some(first), Some(last)) => (last.t - first.t) / 86_400 + 1,
        _ => 0,
    };
    let qty: f64 = entries.iter().map(|entry| entry.qty).sum();
    let cost: f64 = entries.iter().map(Entry::cost).sum();
    let price_now = entries
        .iter()
        .find_map(|entry| entry.price(&state.prices))
        .map(|(price, _)| price);
    let last_close = candles.last().map(|candle| candle.c);
    let (pru, pru_converted) = chart_pru(currency.as_deref(), qty, cost, price_now, last_close);
    Ok(ChartData {
        candles,
        indicators,
        trades,
        pru,
        pru_converted,
        available_days,
        currency,
    })
}

/// Cost per share on the scale of the chart, and whether it had to be converted.
///
/// The cost is in euros, since Trade Republic settles everything in euros. A chart in
/// another currency gets it through the ratio between the price now in euros and the last
/// close of the chart, the same scale as the day curve of the portfolio: the line then
/// marks where the position stops losing money, at today's rate. Without a known
/// currency, or without both prices, there is no line.
fn chart_pru(
    currency: Option<&str>,
    qty: f64,
    cost: f64,
    price_now: Option<f64>,
    last_close: Option<f64>,
) -> (Option<f64>, bool) {
    if qty <= 0.0 || cost <= 0.0 {
        return (None, false);
    }
    let pru = cost / qty;
    match currency {
        Some("EUR") => (Some(pru), false),
        Some(_) => match (price_now, last_close) {
            (Some(now), Some(close)) if now > 0.0 && close > 0.0 => (Some(pru * close / now), true),
            _ => (None, false),
        },
        None => (None, false),
    }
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

pub(crate) fn summarise(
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
    let holdings: Vec<Holding> = entries
        .iter()
        .map(|entry| entry.holding_now(prices))
        .collect();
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
        today_lines: day_lines(entries, prices, today, now),
        periods,
        curve,
        positions,
    }
}

/// The gain of the day split by line, the best first. Every line starts from the same close
/// as the whole portfolio, so that the lines add up to its figure. A line sold today, or one
/// that only paid a dividend today, is kept.
fn day_lines(entries: &[Entry], prices: &PriceBoard, today: NaiveDate, now: i64) -> Vec<DayLine> {
    let holdings: Vec<Holding> = entries.iter().map(|entry| entry.holding.clone()).collect();
    let yesterday = today.pred_opt().unwrap_or(today);
    let day = perf::start_day(&perf::trading_days(&holdings), yesterday);
    let start = perf::end_of_day(day);
    let mut lines: Vec<DayLine> = entries
        .iter()
        .filter(|entry| {
            entry.qty > 0.0
                || entry
                    .holding
                    .movements
                    .iter()
                    .any(|movement| movement.ts > start && movement.ts <= now)
        })
        .map(|entry| {
            let holding = entry.holding_now(prices);
            let own = std::slice::from_ref(&holding);
            let value = entry.value(prices);
            // As for the periods: a line empty at the close is measured from its first
            // operation, else the percentage would compare the gain with almost nothing.
            let found = match perf::first_operation_if_empty(own, start) {
                Some(first) => perf::gain(own, first - 1, 0.0, now, value),
                None => perf::gain(own, start, perf::value_before_now(own, day), now, value),
            };
            DayLine {
                isin: entry.isin.clone(),
                name: entry.name.clone(),
                account: entry.account_kind.clone(),
                gain: found.gain,
                pct: found.pct,
                day_change_pct: prices
                    .get(&entry.isin)
                    .and_then(|live| live.day_change_pct()),
            }
        })
        .collect();
    lines.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    lines
}

#[derive(Debug, Serialize)]
pub struct DayPoint {
    /// Unix seconds UTC.
    t: i64,
    /// Gain of the day at that time, in euros.
    gain: f64,
}

/// Trade Republic prices through the day, by instrument: time in unix seconds and price in
/// euros, oldest first.
type DayPrices = HashMap<String, Vec<(i64, f64)>>;

/// Each aggregate tells the price at its end.
fn day_prices(history: PriceHistory) -> Vec<(i64, f64)> {
    let length = history.resolution / 1000;
    let mut prices: Vec<(i64, f64)> = history
        .aggregates
        .iter()
        .map(|point| (point.time.div_euclid(1000) + length, point.close))
        .collect();
    prices.sort_by_key(|(t, _)| *t);
    prices
}

/// What was held of the instrument of `entry` at `t`: the quantity now, without what has
/// been bought or sold since.
fn qty_at(entry: &Entry, t: i64) -> f64 {
    let since: f64 = entry
        .holding
        .movements
        .iter()
        .filter(|movement| movement.ts > t)
        .map(|movement| match movement.kind {
            Kind::Buy => movement.shares,
            Kind::Sell => -movement.shares,
            Kind::Dividend | Kind::Ignore => 0.0,
        })
        .sum();
    entry.qty - since
}

/// Gain of the day through the day, counted as the figure of the bar is: same starting
/// close, same operations, same Trade Republic prices. Before its first price of the day an
/// instrument stays at that close. The history follows the selling side: each of its prices
/// gets the distance there is now between that side and the value of a share. The last
/// point, at `now`, is the figure of the bar. Empty while no price of the day is known.
fn day_points(
    entries: &[Entry],
    history: &DayPrices,
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> Vec<DayPoint> {
    let yesterday = today.pred_opt().unwrap_or(today);
    let last_night = perf::end_of_day(yesterday);
    let times: BTreeSet<i64> = history
        .values()
        .flatten()
        .map(|(t, _)| *t)
        .filter(|t| *t > last_night && *t < now)
        .collect();
    if times.is_empty() {
        return Vec::new();
    }
    let holdings: Vec<Holding> = entries
        .iter()
        .map(|entry| entry.holding_now(prices))
        .collect();
    let day = perf::start_day(&perf::trading_days(&holdings), yesterday);
    let start = perf::end_of_day(day);
    let value_before = perf::value_before_now(&holdings, day);
    let point = |t: i64, value: f64| DayPoint {
        t,
        gain: perf::gain(&holdings, start, value_before, t, value).gain,
    };
    let price_at = |entry: &Entry, t: i64| {
        let of_the_day = history.get(&entry.isin).and_then(|series| {
            series
                .iter()
                .rev()
                .find(|(at, _)| *at <= t && *at > last_night)
        });
        let shift = entry.holding_now(prices).spread;
        of_the_day.map(|(_, price)| price + shift).or_else(|| {
            let before = entry.holding.closes.range(..=day).next_back();
            before.map(|(_, close)| close + shift)
        })
    };
    let mut points: Vec<DayPoint> = times
        .into_iter()
        .map(|t| {
            let value = entries
                .iter()
                .map(|entry| price_at(entry, t).map_or(0.0, |price| qty_at(entry, t) * price))
                .sum();
            point(t, value)
        })
        .collect();
    let value_now = entries.iter().map(|entry| entry.value(prices)).sum();
    points.push(point(now, value_now));
    points
}

/// Gain of the whole portfolio through the day, from the Trade Republic prices.
#[tauri::command]
pub async fn day_curve(state: State<'_, AppState>) -> Result<Vec<DayPoint>, AppError> {
    let channel = state.history_channel()?;
    let today = today();
    let last_night = perf::end_of_day(today.pred_opt().unwrap_or(today));
    let (entries, wanted) = state
        .db
        .call(move |conn| {
            let entries = read_entries(conn)?;
            // Held now, or traded today.
            let mut wanted = BTreeMap::new();
            for entry in entries.iter().filter(|entry| {
                entry.qty > 0.0 || entry.holding.movements.iter().any(|m| m.ts > last_night)
            }) {
                let exchange = repo::instrument_get(conn, &entry.isin)?
                    .and_then(|row| row.tr_exchange)
                    .unwrap_or_else(|| sync::DEFAULT_EXCHANGE.into());
                wanted.insert(entry.isin.clone(), exchange);
            }
            Ok((entries, wanted))
        })
        .await?;

    // One failure fails the whole curve: without its prices an instrument would stay flat
    // and the curve would give wrong amounts.
    let requests = wanted.into_iter().map(|(isin, exchange)| {
        let channel = channel.clone();
        async move {
            let answer = topics::aggregate_history_day(&channel, &isin, &exchange).await?;
            let history: PriceHistory = models::read(answer)?;
            Ok::<_, AppError>((isin, day_prices(history)))
        }
    });
    let history: DayPrices = futures_util::future::try_join_all(requests)
        .await?
        .into_iter()
        .collect();
    Ok(day_points(
        &entries,
        &history,
        &state.prices,
        today,
        Utc::now().timestamp(),
    ))
}

/// Price of one instrument through the day, counted as its percentage of the day is: from
/// the previous close to the price now, with the Trade Republic prices of the day between
/// them, moved from the selling side to the value of a share.
fn day_spark_points(series: &[(i64, f64)], live: LivePrice, last_night: i64, now: i64) -> Vec<f64> {
    let shift = live.price - live.last;
    let of_the_day = series
        .iter()
        .filter(|(t, _)| *t > last_night && *t < now)
        .map(|(_, price)| price + shift);
    std::iter::once(live.previous_close + shift)
        .chain(of_the_day)
        .chain(std::iter::once(live.price))
        .collect()
}

/// Curves of the day of the instruments of the list, by instrument. One without a price now,
/// or without an answer for its history, has none.
#[tauri::command]
pub async fn day_sparks(state: State<'_, AppState>) -> Result<HashMap<String, Vec<f64>>, AppError> {
    let channel = state.history_channel()?;
    let wanted = state
        .db
        .call(|conn| {
            let mut wanted = BTreeMap::new();
            for (isin, _) in watch_lines(conn)? {
                let exchange = repo::instrument_get(conn, &isin)?
                    .and_then(|row| row.tr_exchange)
                    .unwrap_or_else(|| sync::DEFAULT_EXCHANGE.into());
                wanted.insert(isin, exchange);
            }
            Ok(wanted)
        })
        .await?;
    let last_night = perf::end_of_day(today().pred_opt().unwrap_or_else(today));

    let requests = wanted
        .into_iter()
        .filter_map(|(isin, exchange)| {
            let live = state.prices.get(&isin)?;
            (live.previous_close > 0.0).then_some((isin, exchange, live))
        })
        .map(|(isin, exchange, live)| {
            let channel = channel.clone();
            async move {
                let answer = topics::aggregate_history_day(&channel, &isin, &exchange).await?;
                let history: PriceHistory = models::read(answer)?;
                let series = day_prices(history);
                let points = day_spark_points(&series, live, last_night, Utc::now().timestamp());
                Ok::<_, AppError>((isin, points))
            }
        });
    // Each curve stands alone: one that fails does not take the others away.
    Ok(futures_util::future::join_all(requests)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .collect())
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
        gain_today: {
            let now_held: Vec<Holding> = entries
                .iter()
                .map(|entry| entry.holding_now(prices))
                .collect();
            perf::periods(&now_held, today, now, value)[0].gain
        },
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
    app: AppHandle,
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
    evenements::update_in_background(&app, isin.clone(), false);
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    kind: String,
    params: serde_json::Value,
    rearm: bool,
    armed: bool,
    created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_triggered_at: Option<i64>,
}

#[derive(Serialize)]
pub struct AlertLogView {
    ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    message: String,
}

/// Lines of the journal shown by the screen.
const ALERT_LOG_LINES: u32 = 50;

fn instrument_name(conn: &Connection, isin: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(isin) = isin else {
        return Ok(None);
    };
    Ok(Some(
        repo::instrument_get(conn, isin)?.map_or_else(|| isin.to_owned(), |row| row.name),
    ))
}

/// Every alert, or those of one instrument.
#[tauri::command]
pub async fn alerts_list(
    state: State<'_, AppState>,
    isin: Option<String>,
) -> Result<Vec<AlertView>, AppError> {
    state
        .db
        .call(move |conn| {
            let rows = match &isin {
                Some(isin) => repo::alerts_of(conn, Some(isin))?,
                None => repo::alerts_all(conn)?,
            };
            rows.into_iter()
                .map(|row| {
                    Ok(AlertView {
                        id: row.id,
                        name: instrument_name(conn, row.isin.as_deref())?,
                        isin: row.isin,
                        kind: row.kind,
                        params: serde_json::from_str(&row.params).unwrap_or_default(),
                        rearm: row.rearm,
                        armed: row.armed,
                        created_at: row.created_at,
                        last_triggered_at: row.last_triggered_at,
                    })
                })
                .collect()
        })
        .await
}

/// `isin` is absent for the alert of the portfolio, of which there is only one.
#[tauri::command]
pub async fn alert_add(
    state: State<'_, AppState>,
    isin: Option<String>,
    kind: String,
    params: serde_json::Value,
    rearm: bool,
) -> Result<(), AppError> {
    let rule = Rule::parse(&kind, &params)
        .ok_or_else(|| AppError::Invalid(format!("invalid alert: {kind} {params}")))?;
    let portfolio = matches!(rule, Rule::PortfolioDay { .. });
    if portfolio != isin.is_none() {
        return Err(AppError::Invalid(format!(
            "wrong target for an alert: {kind}"
        )));
    }
    {
        let isin = isin.clone();
        let now = Utc::now().timestamp();
        state
            .db
            .call(move |conn| {
                if matches!(rule, Rule::VsPru { .. }) {
                    let held = repo::held(conn)?
                        .iter()
                        .any(|row| Some(&row.isin) == isin.as_ref() && row.qty > 0.0);
                    if !held {
                        return Err(AppError::Invalid("this instrument is not held".into()));
                    }
                }
                if portfolio {
                    repo::alert_delete_portfolio(conn)?;
                }
                repo::alert_insert(
                    conn,
                    isin.as_deref(),
                    rule.kind(),
                    &rule.params().to_string(),
                    rearm,
                    now,
                )
            })
            .await?;
    }
    state.request_sync(Request::AlertsChanged);
    if let Some(isin) = isin {
        state.check_alerts_now(&isin).await;
        // The candles it reads may be old, or absent: completing them judges it again.
        let market = Arc::clone(&state.market);
        if let Some(series) = chart_series(&state.db, &isin).await? {
            tauri::async_runtime::spawn(async move {
                // A failure is recorded by the request itself.
                let _ = market
                    .refresh(&series.source, &series.symbol, Interval::D1, false)
                    .await;
            });
        }
    }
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

/// The latest alerts that triggered, the newest first.
#[tauri::command]
pub async fn alert_log(state: State<'_, AppState>) -> Result<Vec<AlertLogView>, AppError> {
    state
        .db
        .call(|conn| {
            repo::alert_log_recent(conn, ALERT_LOG_LINES)?
                .into_iter()
                .map(|row| {
                    Ok(AlertLogView {
                        ts: row.ts,
                        name: instrument_name(conn, row.isin.as_deref())?,
                        isin: row.isin,
                        message: row.message,
                    })
                })
                .collect()
        })
        .await
}

/// Held instruments by account, then the watched ones that are not held.
fn watch_lines(conn: &Connection) -> Result<Vec<(String, String)>, AppError> {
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
    Ok(lines)
}

#[tauri::command]
pub async fn watchlist_get(state: State<'_, AppState>) -> Result<Vec<WatchItem>, AppError> {
    let mut items = state
        .db
        .call(|conn| {
            watch_lines(conn)?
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
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), AppError> {
    let (written_key, written) = (key.clone(), value.clone());
    state
        .db
        .call(move |conn| repo::setting_set(conn, &key, &value))
        .await?;
    tray::setting_changed(&app, &written_key, &written);
    Ok(())
}

#[tauri::command]
pub async fn errors_recent(state: State<'_, AppState>) -> Result<Vec<AppErrorRow>, AppError> {
    state
        .db
        .call(|conn| repo::app_errors_recent(conn, ERRORS_SHOWN))
        .await
}

#[cfg(test)]
mod chart_pru_tests {
    use super::*;

    #[test]
    fn a_chart_in_euros_keeps_the_cost_as_it_is() {
        assert_eq!(
            chart_pru(Some("EUR"), 4.0, 40.0, Some(12.0), Some(12.0)),
            (Some(10.0), false)
        );
    }

    #[test]
    fn another_currency_goes_through_the_ratio_of_the_prices() {
        // 10 € per share; the chart closes at 11.5 $ while the price now is 10 €.
        let (pru, converted) = chart_pru(Some("USD"), 4.0, 40.0, Some(10.0), Some(11.5));
        assert!(converted);
        assert!((pru.unwrap() - 11.5).abs() < 1e-9);
    }

    #[test]
    fn nothing_is_drawn_without_a_position_or_a_scale() {
        assert_eq!(
            chart_pru(Some("USD"), 0.0, 40.0, Some(10.0), Some(11.0)),
            (None, false)
        );
        assert_eq!(
            chart_pru(Some("USD"), 4.0, 40.0, None, Some(11.0)),
            (None, false)
        );
        assert_eq!(
            chart_pru(Some("USD"), 4.0, 40.0, Some(10.0), Some(0.0)),
            (None, false)
        );
        assert_eq!(
            chart_pru(None, 4.0, 40.0, Some(10.0), Some(11.0)),
            (None, false)
        );
    }
}

#[cfg(test)]
mod day_curve_tests {
    use super::*;
    use crate::domain::positions::Movement;
    use crate::sync::LivePrice;

    const ISIN: &str = "FR0000120271";
    const OTHER: &str = "US0378331005";

    fn date(number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, number).unwrap()
    }

    /// A time of 2 December 2026, in Paris.
    fn at(hour: i64) -> i64 {
        perf::end_of_day(date(1)) + 1 + hour * 3600
    }

    fn movement(ts: i64, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts,
            kind,
            shares,
            amount,
        }
    }

    /// 10 shares bought before the day, closed at 100 € the day before.
    fn entry(qty: f64, today: Vec<Movement>) -> Entry {
        let mut movements = vec![movement(at(-48), Kind::Buy, 10.0, 900.0)];
        movements.extend(today);
        Entry {
            account_kind: "CTO".into(),
            isin: ISIN.into(),
            name: "Titre".into(),
            qty,
            holding: Holding {
                movements,
                closes: BTreeMap::from([(date(1), 100.0), (date(2), 103.0)]),
                spread: 0.0,
            },
        }
    }

    fn board(price: f64) -> PriceBoard {
        let prices = PriceBoard::default();
        for isin in [ISIN, OTHER] {
            prices.update(
                isin,
                LivePrice {
                    price,
                    last: price,
                    previous_close: 100.0,
                    day: None,
                },
            );
        }
        prices
    }

    /// Times and gains, to the cent, at noon.
    fn gains(entries: &[Entry], series: &[(i64, f64)], price: f64) -> Vec<(i64, f64)> {
        let history = HashMap::from([(ISIN.to_owned(), series.to_vec())]);
        day_points(entries, &history, &board(price), date(2), at(12))
            .iter()
            .map(|point| (point.t, (point.gain * 100.0).round() / 100.0))
            .collect()
    }

    #[test]
    fn starts_from_the_close_and_ends_on_the_figure_of_the_bar() {
        let entries = [entry(10.0, Vec::new())];
        let found = gains(&entries, &[(at(9), 101.0), (at(10), 99.0)], 102.0);
        assert_eq!(found, [(at(9), 10.0), (at(10), -10.0), (at(12), 20.0)]);
        let holdings = [entries[0].holding.clone()];
        let bar = perf::periods(&holdings, date(2), at(12), 1020.0)[0].gain;
        assert!((bar - 20.0).abs() < 1e-9);
    }

    #[test]
    fn a_buy_of_the_day_counts_only_from_its_time() {
        // 5 more at 110 € at 10:00.
        let entries = [entry(15.0, vec![movement(at(10), Kind::Buy, 5.0, 550.0)])];
        let found = gains(&entries, &[(at(9), 105.0), (at(11), 111.0)], 111.0);
        assert_eq!(found, [(at(9), 50.0), (at(11), 115.0), (at(12), 115.0)]);
    }

    #[test]
    fn the_lines_of_the_day_add_up_to_the_figure_of_the_bar() {
        // Held and partly paid out, sold today, bought today, and sold before the day.
        let held = entry(10.0, vec![movement(at(8), Kind::Dividend, 0.0, 7.0)]);
        let mut sold = entry(0.0, vec![movement(at(10), Kind::Sell, 10.0, 1040.0)]);
        sold.account_kind = "PEA".into();
        let mut bought = entry(2.0, Vec::new());
        bought.isin = OTHER.into();
        bought.holding.movements = vec![movement(at(9), Kind::Buy, 2.0, 190.0)];
        let mut gone = entry(0.0, vec![movement(at(-24), Kind::Sell, 10.0, 990.0)]);
        gone.account_kind = "CRYPTO".into();
        let entries = [held, sold, bought, gone];

        let summary = summarise(&entries, &board(102.0), date(2), at(12));
        let found: Vec<(&str, &str, f64)> = summary
            .today_lines
            .iter()
            .map(|line| (line.isin.as_str(), line.account.as_str(), line.gain))
            .collect();
        assert_eq!(
            found,
            [
                (ISIN, "PEA", 40.0),
                (ISIN, "CTO", 27.0),
                (OTHER, "CTO", 14.0)
            ]
        );
        let sum: f64 = summary.today_lines.iter().map(|line| line.gain).sum();
        assert!((sum - summary.today.gain).abs() < 1e-9);
        // Bought today: compared with what was paid.
        let pct = summary.today_lines[2].pct.unwrap();
        assert!((pct - 14.0 / 190.0 * 100.0).abs() < 0.01, "{pct}");
    }

    #[test]
    fn a_sale_of_the_day_keeps_its_gain() {
        let entries = [entry(0.0, vec![movement(at(10), Kind::Sell, 10.0, 1040.0)])];
        let found = gains(&entries, &[(at(9), 102.0), (at(11), 90.0)], 90.0);
        assert_eq!(found, [(at(9), 20.0), (at(11), 40.0), (at(12), 40.0)]);
    }

    #[test]
    fn an_instrument_without_a_price_yet_stays_at_its_close() {
        let mut other = entry(10.0, Vec::new());
        other.isin = OTHER.into();
        let entries = [entry(10.0, Vec::new()), other];
        let history = HashMap::from([
            (ISIN.to_owned(), vec![(at(9), 101.0)]),
            (OTHER.to_owned(), vec![(at(11), 104.0)]),
        ]);
        let points = day_points(&entries, &history, &board(101.0), date(2), at(12));
        assert!((points[0].gain - 10.0).abs() < 1e-9);
        assert!((points[1].gain - 50.0).abs() < 1e-9);
    }

    #[test]
    fn the_history_is_moved_to_the_value_of_a_share() {
        let entries = [entry(10.0, Vec::new())];
        let prices = PriceBoard::default();
        prices.update(
            ISIN,
            LivePrice {
                price: 102.5,
                last: 102.0,
                previous_close: 100.0,
                day: None,
            },
        );
        let history = HashMap::from([(ISIN.to_owned(), vec![(at(9), 101.0)])]);
        let points = day_points(&entries, &history, &prices, date(2), at(12));
        assert!((points[0].gain - 10.0).abs() < 1e-9);
        assert!((points[1].gain - 20.0).abs() < 1e-9);
    }

    #[test]
    fn a_saturday_gains_nothing_from_the_gap_between_buying_and_selling() {
        // Closed on Friday the 4th at 100 €, on the selling side. The quote has not moved:
        // a share is now worth the middle of the two sides.
        let mut held = entry(10.0, Vec::new());
        held.holding.closes = BTreeMap::from([(date(4), 100.0)]);
        let entries = [held];
        let prices = PriceBoard::default();
        prices.update(
            ISIN,
            LivePrice {
                price: 100.5,
                last: 100.0,
                previous_close: 100.0,
                day: Some(date(4)),
            },
        );
        let noon = perf::end_of_day(date(4)) + 1 + 12 * 3600;

        let summary = summarise(&entries, &prices, date(5), noon);
        assert!((summary.total - 1005.0).abs() < 1e-9);
        assert!(summary.today.gain.abs() < 1e-9, "{}", summary.today.gain);
        assert!(summary.today_lines[0].gain.abs() < 1e-9);
        assert_eq!(summary.today_lines[0].day_change_pct, Some(0.0));
        let line = detail(&entries, &prices, date(5), noon).unwrap();
        assert!(line.gain_today.abs() < 1e-9, "{}", line.gain_today);
        // A crypto trades on Saturdays: the curve then has times, where a share stays flat.
        let history = HashMap::from([(OTHER.to_owned(), vec![(noon - 3600, 50.0)])]);
        let points = day_points(&entries, &history, &prices, date(5), noon);
        assert_eq!(points.len(), 2);
        assert!(points.iter().all(|point| point.gain.abs() < 1e-9));
    }

    #[test]
    fn nothing_without_a_price_of_the_day() {
        let entries = [entry(10.0, Vec::new())];
        assert!(gains(&entries, &[(at(-30), 99.0)], 100.0).is_empty());
        assert!(gains(&entries, &[], 100.0).is_empty());
    }

    #[test]
    fn a_curve_of_the_list_goes_from_the_previous_close_to_the_price_now() {
        let live = LivePrice {
            price: 102.5,
            last: 102.0,
            previous_close: 100.0,
            day: None,
        };
        let series = [
            (at(-30), 90.0),
            (at(9), 99.0),
            (at(10), 101.0),
            (at(13), 80.0),
        ];
        let found = day_spark_points(&series, live, perf::end_of_day(date(1)), at(12));
        assert_eq!(found, [100.5, 99.5, 101.5, 102.5]);
        let closed = day_spark_points(&[], live, perf::end_of_day(date(1)), at(12));
        assert_eq!(closed, [100.5, 102.5]);
    }

    #[test]
    fn an_aggregate_tells_the_price_at_its_end() {
        let history: PriceHistory = models::read(serde_json::json!({
            "resolution": 600_000,
            "aggregates": [{ "time": 1_796_194_800_000_i64, "close": "42.5" }]
        }))
        .unwrap();
        assert_eq!(day_prices(history), [(1_796_195_400, 42.5)]);
    }
}

#[cfg(test)]
mod chart_indicator_tests {
    use super::*;

    fn bars(count: usize) -> Vec<Candle> {
        (0..count)
            .map(|i| {
                let close = 100.0 + (i as f64 * 0.7).sin() * 5.0 + i as f64 * 0.1;
                Candle {
                    t: 1_700_000_000 + i as i64 * 86_400,
                    o: close - 0.3,
                    h: close + 1.0,
                    l: close - 1.0,
                    c: close,
                    v: 1000.0,
                }
            })
            .collect()
    }

    fn spec(kind: IndicatorKind, period: Option<usize>, params: &[f64]) -> IndicatorSpec {
        IndicatorSpec {
            id: "x".into(),
            kind,
            period,
            params: params.to_vec(),
        }
    }

    fn names(series: &IndicatorSeries) -> Vec<&'static str> {
        series.lines.iter().map(|line| line.name).collect()
    }

    #[test]
    fn stochastic_and_atr_are_drawn_from_the_candles() {
        let candles = bars(60);
        let stoch = compute(&spec(IndicatorKind::Stoch, None, &[]), &candles).unwrap();
        assert_eq!(names(&stoch), ["k", "d"]);
        assert_eq!(stoch.lines[0].values.len(), 60);
        assert!(stoch.lines[1].values[59].is_some());
        let atr = compute(&spec(IndicatorKind::Atr, Some(10), &[]), &candles).unwrap();
        assert!(atr.lines[0].values[10].is_some());
        assert!(atr.lines[0].values[9].is_none());
    }

    #[test]
    fn settings_change_the_result() {
        let candles = bars(80);
        let wide = compute(&spec(IndicatorKind::Boll, None, &[3.0]), &candles).unwrap();
        let narrow = compute(&spec(IndicatorKind::Boll, None, &[1.0]), &candles).unwrap();
        let (high, low) = (
            wide.lines[0].values[70].unwrap(),
            narrow.lines[0].values[70].unwrap(),
        );
        assert!(high > low);
        let macd = compute(&spec(IndicatorKind::Macd, Some(5), &[10.0, 3.0]), &candles).unwrap();
        // The signal starts at the 10th bar of the line, plus 3 for its own average.
        assert_eq!(
            macd.lines[1].values.iter().position(Option::is_some),
            Some(10 - 1 + 3 - 1)
        );
    }

    #[test]
    fn wrong_settings_are_refused() {
        let candles = bars(30);
        for bad in [
            spec(IndicatorKind::Macd, Some(26), &[12.0]),
            spec(IndicatorKind::Macd, Some(12), &[26.5]),
            spec(IndicatorKind::Boll, None, &[9.0]),
            spec(IndicatorKind::Stoch, None, &[0.0]),
            spec(IndicatorKind::Atr, Some(1), &[]),
        ] {
            assert!(compute(&bad, &candles).is_err(), "{bad:?}");
        }
    }
}
