//! Calls made by the screen.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use chrono::{DateTime, Months, NaiveDate, NaiveTime, TimeZone, Utc};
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
    let price_now = entries.iter().find_map(|entry| entry.price(&state.prices)).map(|(price, _)| price);
    let last_close = candles.last().map(|candle| candle.c);
    let (pru, pru_converted) = chart_pru(
        currency.as_deref(),
        qty,
        cost,
        price_now,
        last_close,
    );
    Ok(ChartData {
        candles,
        indicators,
        trades,
        pru,
        pru_converted,
        available_days,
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
            (Some(now), Some(close)) if now > 0.0 && close > 0.0 => {
                (Some(pru * close / now), true)
            }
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

#[derive(Serialize)]
pub struct DayPoint {
    /// Unix seconds UTC.
    t: i64,
    value: f64,
}

/// What one instrument held brings to the curve of the day.
struct DaySeries {
    qty: f64,
    /// Price now, in euros.
    price: f64,
    /// Trade Republic close of the day before, in euros: where the gain of the day starts.
    previous: Option<f64>,
    /// Candles of five minutes, oldest first, in the unit of the exchange.
    candles: Vec<Candle>,
}

/// Midnight in Paris of the day of `ts`.
fn paris_midnight(ts: i64) -> Option<i64> {
    let day = DateTime::from_timestamp(ts, 0)?
        .with_timezone(&Paris)
        .date_naive();
    Paris
        .from_local_datetime(&day.and_time(NaiveTime::MIN))
        .earliest()
        .map(|date| date.timestamp())
}

/// Value of the portfolio over the last day with candles. Each series is scaled so that the
/// last candle of the day before lands on the close of the day before, the zero of the gain:
/// an exchange in another currency still gives euros, and the curve starts where the gain
/// does. Without that close the series ends at its price now. An instrument that has not
/// traded that day stays flat. A last point at `now` carries the live prices.
fn day_points(series: &[DaySeries], now: i64) -> Vec<DayPoint> {
    let Some(latest) = series
        .iter()
        .filter_map(|line| line.candles.last())
        .map(|candle| candle.t)
        .max()
    else {
        return Vec::new();
    };
    let Some(start) = paris_midnight(latest) else {
        return Vec::new();
    };
    // Each line: its candles of the day, the factor from its unit to euros, and the price it
    // holds until its first candle (its last close of the day before).
    let days: Vec<(&DaySeries, &[Candle], f64, f64)> = series
        .iter()
        .map(|line| {
            let from = line.candles.partition_point(|candle| candle.t < start);
            let today = &line.candles[from..];
            let before = line.candles[..from].last().map(|candle| candle.c);
            let scale = match (line.previous, before, today.last()) {
                (Some(previous), Some(before), _) if previous > 0.0 && before > 0.0 => {
                    previous / before
                }
                (_, _, Some(last)) if last.c > 0.0 => line.price / last.c,
                _ => 1.0,
            };
            // Without that close, the opening is the best guess.
            let rest = before.or_else(|| today.first().map(|candle| candle.o));
            (line, today, scale, rest.unwrap_or(0.0))
        })
        .collect();
    let mut times: Vec<i64> = days
        .iter()
        .flat_map(|(_, candles, _, _)| candles.iter().map(|candle| candle.t))
        .collect();
    times.sort_unstable();
    times.dedup();
    // No candle at all: the instrument stays at the close of the day before, and only the
    // last point, from the live prices, tells where it stands.
    let flat: f64 = days
        .iter()
        .filter(|(_, candles, _, _)| candles.is_empty())
        .map(|(line, _, _, _)| line.qty * line.previous.unwrap_or(line.price))
        .sum();
    let mut points: Vec<DayPoint> = times
        .into_iter()
        .map(|t| {
            let value = days
                .iter()
                .filter(|(_, candles, _, _)| !candles.is_empty())
                .map(|(line, candles, scale, rest)| {
                    let seen = candles.partition_point(|candle| candle.t <= t);
                    // Before its first candle (a market not yet open), it stays at its last
                    // close: its gap at the opening belongs to the opening.
                    let price = match seen.checked_sub(1) {
                        Some(i) => candles[i].c,
                        None => *rest,
                    };
                    line.qty * price * scale
                })
                .sum::<f64>();
            DayPoint {
                t,
                value: value + flat,
            }
        })
        .collect();
    // The last candle may be old, or come from another exchange than the live price: the
    // curve then ends on the value shown in the bar.
    if let Some(last) = points.last() {
        if now > last.t && paris_midnight(now) == Some(start) {
            let value = series.iter().map(|line| line.qty * line.price).sum();
            points.push(DayPoint { t: now, value });
        }
    }
    points
}

/// Value of the whole portfolio through the last day, from the candles of five minutes.
#[tauri::command]
pub async fn day_curve(state: State<'_, AppState>) -> Result<Vec<DayPoint>, AppError> {
    let (entries, sources) = state
        .db
        .call(|conn| {
            let entries = read_entries(conn)?;
            let mut sources = HashMap::new();
            for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
                if sources.contains_key(&entry.isin) {
                    continue;
                }
                let main = repo::sources(conn, &entry.isin)?
                    .into_iter()
                    .next()
                    .map(|row| (row.source, row.symbol));
                if let Some(found) = repo::chart_choice(conn, &entry.isin)?.or(main) {
                    sources.insert(entry.isin.clone(), found);
                }
            }
            Ok((entries, sources))
        })
        .await?;

    // One line per instrument, even when two accounts hold it.
    let today = today();
    let mut held: BTreeMap<String, (f64, f64, Option<f64>)> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        let Some((price, _)) = entry.price(&state.prices) else {
            continue;
        };
        // The close the gain of the day starts from.
        let previous = entry
            .holding
            .closes
            .range(..today)
            .next_back()
            .map(|(_, close)| *close);
        held.entry(entry.isin.clone())
            .or_insert((0.0, price, previous))
            .0 += entry.qty;
    }
    let market = &state.market;
    let series = futures_util::future::join_all(held.into_iter().filter_map(
        |(isin, (qty, price, previous))| {
            let (source, symbol) = sources.get(&isin)?.clone();
            Some(async move {
                // A failure is recorded by the request; the cache then has to do.
                let _ = market
                    .refresh(&source, &symbol, Interval::M5, false)
                    .await;
                let candles = market
                    .cached(&source, &symbol, Interval::M5)
                    .await
                    .unwrap_or_default();
                DaySeries {
                    qty,
                    price,
                    previous,
                    candles,
                }
            })
        },
    ))
    .await;
    Ok(day_points(&series, Utc::now().timestamp()))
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
        assert_eq!(chart_pru(Some("USD"), 0.0, 40.0, Some(10.0), Some(11.0)), (None, false));
        assert_eq!(chart_pru(Some("USD"), 4.0, 40.0, None, Some(11.0)), (None, false));
        assert_eq!(chart_pru(Some("USD"), 4.0, 40.0, Some(10.0), Some(0.0)), (None, false));
        assert_eq!(chart_pru(None, 4.0, 40.0, Some(10.0), Some(11.0)), (None, false));
    }
}

#[cfg(test)]
mod day_curve_tests {
    use super::*;

    // 10:00, 10:05 and 10:10 in Paris on 2 December 2026.
    const T0: i64 = 1_796_202_000;

    fn candle(t: i64, open: f64, close: f64) -> Candle {
        Candle {
            t,
            o: open,
            h: open.max(close),
            l: open.min(close),
            c: close,
            v: 1.0,
        }
    }

    #[test]
    fn adds_the_instruments_and_ends_at_their_price_now() {
        let series = [
            DaySeries {
                qty: 2.0,
                price: 11.0,
                previous: None,
                candles: vec![candle(T0, 10.0, 10.0), candle(T0 + 300, 10.0, 11.0)],
            },
            // Another currency: the scale brings it back to euros (price now 50 €).
            DaySeries {
                qty: 1.0,
                price: 50.0,
                previous: None,
                candles: vec![candle(T0, 100.0, 100.0), candle(T0 + 300, 100.0, 100.0)],
            },
        ];
        let points = day_points(&series, 0);
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].t, T0);
        assert!((points[0].value - (2.0 * 10.0 + 50.0)).abs() < 1e-9);
        assert!((points[1].value - (2.0 * 11.0 + 50.0)).abs() < 1e-9);
    }

    #[test]
    fn an_instrument_without_candles_that_day_stays_flat() {
        let yesterday = T0 - 86_400;
        let series = [
            DaySeries {
                qty: 1.0,
                price: 10.0,
                previous: None,
                candles: vec![candle(T0, 10.0, 12.0)],
            },
            DaySeries {
                qty: 3.0,
                price: 5.0,
                previous: None,
                candles: vec![candle(yesterday, 4.0, 4.5)],
            },
        ];
        let points = day_points(&series, 0);
        assert_eq!(points.len(), 1);
        assert!((points[0].value - (10.0 + 15.0)).abs() < 1e-9);
    }

    #[test]
    fn a_market_not_yet_open_stays_at_its_last_close() {
        let yesterday = T0 - 86_400;
        let series = [
            DaySeries {
                qty: 1.0,
                price: 10.0,
                previous: Some(10.0),
                candles: vec![candle(yesterday, 10.0, 10.0), candle(T0, 10.0, 10.5)],
            },
            // Opens 5 minutes later, 2 % under its close: the gap comes with its first candle.
            DaySeries {
                qty: 1.0,
                price: 98.0,
                previous: Some(100.0),
                candles: vec![candle(yesterday, 100.0, 100.0), candle(T0 + 300, 98.0, 98.0)],
            },
        ];
        let points = day_points(&series, 0);
        assert_eq!(points.len(), 2);
        assert!((points[0].value - (10.5 + 100.0)).abs() < 1e-9);
        assert!((points[1].value - (10.5 + 98.0)).abs() < 1e-9);
    }

    #[test]
    fn nothing_without_candles() {
        assert!(day_points(&[], 0).is_empty());
    }

    #[test]
    fn starts_from_the_close_of_the_day_before_and_ends_at_the_live_price() {
        let yesterday = T0 - 86_400;
        // Closed at 100 €; peaked at 101 € during the day; the live price is 99.7 €, while
        // the last candle, old, still says 100.4 €. The curve must still pass above 100.
        let series = [DaySeries {
            qty: 10.0,
            price: 99.7,
            previous: Some(100.0),
            candles: vec![
                candle(yesterday, 100.0, 100.0),
                candle(T0, 100.0, 101.0),
                candle(T0 + 300, 101.0, 100.4),
            ],
        }];
        let points = day_points(&series, T0 + 900);
        assert_eq!(points.len(), 3);
        assert!((points[0].value - 1010.0).abs() < 1e-9);
        assert!((points[1].value - 1004.0).abs() < 1e-9);
        assert_eq!(points[2].t, T0 + 900);
        assert!((points[2].value - 997.0).abs() < 1e-9);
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
