//! Technical reading of the instrument sheet (§ 6.3 b to e): performances, other
//! units of time and seasonality.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, Months, NaiveDate};
use serde::Serialize;

use crate::domain::indicators;
use crate::market::candles::Candle;

/// A year is kept only when its closes are this close to the edges of the window.
const MAX_GAP_DAYS: i64 = 7;
const MIN_YEARS: usize = 5;
const WINDOW_DAYS: u64 = 30;
const RECENT_YEARS: usize = 10;
const FOUR_HOURS: i64 = 4 * 3600;
const RSI_BULLISH: f64 = 55.0;
const RSI_BEARISH: f64 = 45.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayClose {
    pub t: NaiveDate,
    pub c: f64,
}

/// A turning point needs this many candles on each side.
const PIVOT_SPAN: usize = 5;
/// Turning points are sought in the last year of candles.
const PIVOT_CANDLES: usize = 260;
/// Levels kept on each side of the last close.
const LEVELS_KEPT: usize = 3;

/// A price where the market has turned.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// Average of the turning points.
    pub price: f64,
    /// How many turning points are there.
    pub touches: usize,
    /// Time of the most recent one.
    pub last: i64,
}

/// The levels around the last close, the nearest first.
#[derive(Debug, Default, PartialEq)]
pub struct Levels {
    pub supports: Vec<Level>,
    pub resistances: Vec<Level>,
}

/// Supports and resistances from the highs and lows of daily candles. Turning points closer
/// than `atr` to the lowest of a group (1,5 % of the price without it) make one level.
pub fn levels(daily: &[Candle], atr: Option<f64>) -> Levels {
    let daily = &daily[daily.len().saturating_sub(PIVOT_CANDLES)..];
    let Some(close) = daily.last().map(|candle| candle.c) else {
        return Levels::default();
    };
    let mut pivots: Vec<(f64, i64)> = Vec::new();
    for (index, window) in daily.windows(2 * PIVOT_SPAN + 1).enumerate() {
        let candle = &daily[index + PIVOT_SPAN];
        let (before, rest) = window.split_at(PIVOT_SPAN);
        let after = &rest[1..];
        // Strictly beyond what precedes, so that a flat top counts once.
        if before.iter().all(|other| candle.h > other.h)
            && after.iter().all(|other| candle.h >= other.h)
        {
            pivots.push((candle.h, candle.t));
        }
        if before.iter().all(|other| candle.l < other.l)
            && after.iter().all(|other| candle.l <= other.l)
        {
            pivots.push((candle.l, candle.t));
        }
    }
    pivots.sort_by(|a, b| a.0.total_cmp(&b.0));

    let tolerance = atr.unwrap_or(close * 0.015);
    let mut found: Vec<Level> = Vec::new();
    let mut lowest = 0.0;
    for (price, time) in pivots {
        match found.last_mut() {
            Some(level) if price - lowest <= tolerance => {
                level.price += (price - level.price) / (level.touches + 1) as f64;
                level.touches += 1;
                level.last = level.last.max(time);
            }
            _ => {
                lowest = price;
                found.push(Level {
                    price,
                    touches: 1,
                    last: time,
                });
            }
        }
    }
    let (mut supports, mut resistances): (Vec<Level>, Vec<Level>) =
        found.into_iter().partition(|level| level.price < close);
    supports.reverse();
    supports.truncate(LEVELS_KEPT);
    resistances.truncate(LEVELS_KEPT);
    Levels {
        supports,
        resistances,
    }
}

/// One of the eight cards of the Performances section.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performance {
    pub label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_day: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_close: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_year_pct: Option<f64>,
    /// The closes since the start, for the small curve of the card.
    pub closes: Vec<DayClose>,
}

enum Span {
    Days(u64),
    Months(u32),
    YearStart,
}

const SPANS: [(&str, Span); 8] = [
    ("1 semaine", Span::Days(7)),
    ("1 mois", Span::Months(1)),
    ("3 mois", Span::Months(3)),
    ("6 mois", Span::Months(6)),
    ("Depuis le 1er janvier", Span::YearStart),
    ("1 an", Span::Months(12)),
    ("3 ans", Span::Months(36)),
    ("5 ans", Span::Months(60)),
];

/// Performance over each span, from the last close to the last close on or before the
/// target date. `None` for a span the history does not reach.
pub fn performances(closes: &BTreeMap<NaiveDate, f64>) -> Vec<Performance> {
    let Some((&last_day, &last)) = closes.iter().next_back() else {
        return Vec::new();
    };
    SPANS
        .iter()
        .map(|(label, span)| {
            let target = match span {
                Span::Days(days) => last_day.checked_sub_days(Days::new(*days)),
                Span::Months(months) => last_day.checked_sub_months(Months::new(*months)),
                Span::YearStart => NaiveDate::from_ymd_opt(last_day.year() - 1, 12, 31),
            };
            let start = target.and_then(|target| closes.range(..=target).next_back());
            let mut card = Performance {
                label,
                start_day: None,
                start_close: None,
                pct: None,
                per_year_pct: None,
                closes: Vec::new(),
            };
            if let Some((&day, &close)) = start.filter(|(_, close)| **close > 0.0) {
                let ratio = last / close;
                card.start_day = Some(day);
                card.start_close = Some(close);
                card.pct = Some((ratio - 1.0) * 100.0);
                card.per_year_pct = match span {
                    Span::Months(months) if *months >= 36 => {
                        Some((ratio.powf(12.0 / f64::from(*months)) - 1.0) * 100.0)
                    }
                    _ => None,
                };
                card.closes = closes
                    .range(day..)
                    .map(|(day, close)| DayClose { t: *day, c: *close })
                    .collect();
            }
            card
        })
        .collect()
}

/// Candles of 4 hours, cut on universal time (0 h to 4 h, 4 h to 8 h...), from hourly ones.
/// `hourly` must be in time order.
pub fn four_hours(hourly: &[Candle]) -> Vec<Candle> {
    let mut grouped: Vec<Candle> = Vec::new();
    for candle in hourly {
        let start = candle.t - candle.t.rem_euclid(FOUR_HOURS);
        match grouped.last_mut() {
            Some(group) if group.t == start => {
                group.h = group.h.max(candle.h);
                group.l = group.l.min(candle.l);
                group.c = candle.c;
                group.v += candle.v;
            }
            _ => grouped.push(Candle {
                t: start,
                ..*candle
            }),
        }
    }
    grouped
}

/// One line of the table of the other units of time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeframe {
    pub unit: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vs_ema20: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vs_sma50: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vs_sma200: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub macd_rising: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsi: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stoch_k: Option<f64>,
    pub score: i32,
    pub reading: &'static str,
    /// `pos`, `warn` or `neg`.
    pub tone: &'static str,
}

/// Label and colour of a score (§ 6.3 d).
pub fn reading(score: i32) -> (&'static str, &'static str) {
    match score {
        3.. => ("Haussier", "pos"),
        1..=2 => ("Plutôt haussier", "pos"),
        0 => ("Neutre", "warn"),
        -2..=-1 => ("Plutôt baissier", "neg"),
        ..=-3 => ("Baissier", "neg"),
    }
}

fn last_value(line: &indicators::Line) -> Option<f64> {
    line.last().copied().flatten()
}

/// Position against the averages, momentum and score of one unit of time.
pub fn timeframe(unit: &'static str, candles: &[Candle]) -> Timeframe {
    let closes: Vec<f64> = candles.iter().map(|candle| candle.c).collect();
    let highs: Vec<f64> = candles.iter().map(|candle| candle.h).collect();
    let lows: Vec<f64> = candles.iter().map(|candle| candle.l).collect();
    let last = closes.last().copied();
    let above = |average: indicators::Line| Some(last? > last_value(&average)?);
    let vs_ema20 = above(indicators::ema(&closes, 20));
    let vs_sma50 = above(indicators::sma(&closes, 50));
    let vs_sma200 = above(indicators::sma(&closes, 200));
    let histogram = indicators::macd(&closes, 12, 26, 9).histogram;
    let macd_rising = match histogram.as_slice() {
        [.., Some(before), Some(now)] => Some(now >= before),
        _ => None,
    };
    let rsi = last_value(&indicators::rsi(&closes, 14));
    let stoch_k = last_value(&indicators::stochastic(&highs, &lows, &closes, 14, 3, 3).k);

    let vote = |above: Option<bool>| match above {
        Some(true) => 1,
        Some(false) => -1,
        None => 0,
    };
    let mut score = vote(vs_ema20) + vote(vs_sma50) + vote(vs_sma200) + vote(macd_rising);
    score += match rsi {
        Some(rsi) if rsi > RSI_BULLISH => 1,
        Some(rsi) if rsi < RSI_BEARISH => -1,
        _ => 0,
    };
    let (label, tone) = reading(score);
    Timeframe {
        unit,
        vs_ema20,
        vs_sma50,
        vs_sma200,
        macd_rising,
        rsi: rsi.map(f64::round),
        stoch_k: stoch_k.map(f64::round),
        score,
        reading: label,
        tone,
    }
}

/// The values behind one line of the table, for the data sent to Claude. Each one is
/// computed like in `timeframe`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimeframeValues {
    pub ema20: Option<f64>,
    pub sma50: Option<f64>,
    pub sma200: Option<f64>,
    pub close: Option<f64>,
    pub macd: Option<f64>,
    pub signal: Option<f64>,
    pub histogram: Option<f64>,
    pub histogram_before: Option<f64>,
    pub rsi: Option<f64>,
    pub stoch_k: Option<f64>,
    pub stoch_d: Option<f64>,
}

pub fn timeframe_values(candles: &[Candle]) -> TimeframeValues {
    let closes: Vec<f64> = candles.iter().map(|candle| candle.c).collect();
    let highs: Vec<f64> = candles.iter().map(|candle| candle.h).collect();
    let lows: Vec<f64> = candles.iter().map(|candle| candle.l).collect();
    let macd = indicators::macd(&closes, 12, 26, 9);
    let stoch = indicators::stochastic(&highs, &lows, &closes, 14, 3, 3);
    let before = macd
        .histogram
        .len()
        .checked_sub(2)
        .and_then(|index| macd.histogram[index]);
    TimeframeValues {
        ema20: last_value(&indicators::ema(&closes, 20)),
        sma50: last_value(&indicators::sma(&closes, 50)),
        sma200: last_value(&indicators::sma(&closes, 200)),
        close: closes.last().copied(),
        macd: last_value(&macd.macd),
        signal: last_value(&macd.signal),
        histogram: last_value(&macd.histogram),
        histogram_before: before,
        rsi: last_value(&indicators::rsi(&closes, 14)),
        stoch_k: last_value(&stoch.k),
        stoch_d: last_value(&stoch.d),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PathPoint {
    pub k: u32,
    pub mean: f64,
    pub p25: f64,
    pub p75: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonthAverage {
    pub month: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct YearPerformance {
    pub year: i32,
    pub pct: f64,
}

/// What the same window of the calendar did in the past years. Every figure is in percent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Season {
    pub title: String,
    pub mean_pct: f64,
    pub up: usize,
    pub total: usize,
    pub trough_pct: f64,
    pub last10_pct: f64,
    pub last10_up: usize,
    pub last10_total: usize,
    pub path: Vec<PathPoint>,
    pub months: Vec<MonthAverage>,
    pub years: Vec<YearPerformance>,
}

/// `(month, day)` of today and of 30 days later.
pub fn season_window(today: NaiveDate) -> ((u32, u32), (u32, u32)) {
    let end = today
        .checked_add_days(Days::new(WINDOW_DAYS))
        .unwrap_or(today);
    ((today.month(), today.day()), (end.month(), end.day()))
}

/// The date of `(month, day)` in `year`; 29 February becomes 28 February in other years.
fn date_in(year: i32, (month, day): (u32, u32)) -> Option<NaiveDate> {
    (1..=day)
        .rev()
        .take(3)
        .find_map(|day| NaiveDate::from_ymd_opt(year, month, day))
}

/// Value at rank `p` of an ascending list, interpolated between the two nearest.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = p * (sorted.len() - 1) as f64;
    let below = rank.floor() as usize;
    let above = rank.ceil() as usize;
    sorted[below] + (sorted[above] - sorted[below]) * (rank - below as f64)
}

/// One past year of the window.
struct Pass {
    year: i32,
    perf: f64,
    trough: f64,
    /// Value at each day of the window, from the start.
    path: Vec<f64>,
}

fn last_close_before(
    closes: &BTreeMap<NaiveDate, f64>,
    day: NaiveDate,
) -> Option<(NaiveDate, f64)> {
    closes
        .range(..=day)
        .next_back()
        .map(|(day, close)| (*day, *close))
}

/// Seasonality of the window `start` to `end` (month and day), seen from `today`.
/// `None` with fewer than five complete years.
pub fn seasonality(
    closes: &BTreeMap<NaiveDate, f64>,
    start: (u32, u32),
    end: (u32, u32),
    today: NaiveDate,
) -> Option<Season> {
    let first_year = closes.keys().next()?.year();
    let wraps = end < start;
    // Length of the window, counted in a year without 29 February.
    let reference = date_in(2023, start)?;
    let reference_end = date_in(if wraps { 2024 } else { 2023 }, end)?;
    let length = (reference_end - reference).num_days().max(0) as u32;

    let mut passes: Vec<Pass> = Vec::new();
    for year in first_year..=today.year() {
        let (Some(from), Some(to)) = (date_in(year, start), date_in(year + i32::from(wraps), end))
        else {
            continue;
        };
        if to >= today {
            continue;
        }
        let Some((first_day, first)) = last_close_before(closes, from) else {
            continue;
        };
        let Some((last_day, last)) = last_close_before(closes, to) else {
            continue;
        };
        let covered = (from - first_day).num_days() <= MAX_GAP_DAYS
            && last_day >= from
            && (to - last_day).num_days() <= MAX_GAP_DAYS;
        if !covered || first <= 0.0 {
            continue;
        }
        let lowest = closes
            .range(from..=to)
            .map(|(_, close)| *close)
            .fold(f64::INFINITY, f64::min);
        let path = (0..=length)
            .map(|k| {
                let day = from
                    .checked_add_days(Days::new(u64::from(k)))
                    .unwrap_or(to)
                    .min(to);
                let close = last_close_before(closes, day).map_or(first, |(_, close)| close);
                (close / first - 1.0) * 100.0
            })
            .collect();
        passes.push(Pass {
            year,
            perf: (last / first - 1.0) * 100.0,
            trough: (lowest / first - 1.0) * 100.0,
            path,
        });
    }
    if passes.len() < MIN_YEARS {
        return None;
    }

    let mean = |values: &mut dyn Iterator<Item = f64>| {
        let (sum, count) = values.fold((0.0, 0), |(sum, count), value| (sum + value, count + 1));
        sum / f64::from(count.max(1))
    };
    let recent = &passes[passes.len().saturating_sub(RECENT_YEARS)..];
    let path = (0..=length as usize)
        .map(|k| {
            let mut values: Vec<f64> = passes.iter().map(|pass| pass.path[k]).collect();
            let average = mean(&mut values.iter().copied());
            values.sort_by(f64::total_cmp);
            PathPoint {
                k: k as u32,
                mean: average,
                p25: percentile(&values, 0.25),
                p75: percentile(&values, 0.75),
            }
        })
        .collect();
    Some(Season {
        title: format!(
            "Du {:02}/{:02} au {:02}/{:02}, historiquement",
            start.1, start.0, end.1, end.0
        ),
        mean_pct: mean(&mut passes.iter().map(|pass| pass.perf)),
        up: passes.iter().filter(|pass| pass.perf > 0.0).count(),
        total: passes.len(),
        trough_pct: mean(&mut passes.iter().map(|pass| pass.trough)),
        last10_pct: mean(&mut recent.iter().map(|pass| pass.perf)),
        last10_up: recent.iter().filter(|pass| pass.perf > 0.0).count(),
        last10_total: recent.len(),
        path,
        months: monthly_averages(closes, today),
        years: passes
            .iter()
            .map(|pass| YearPerformance {
                year: pass.year,
                pct: pass.perf,
            })
            .collect(),
    })
}

/// Average return of each calendar month over the years where it is complete. The month
/// in progress is left out.
fn monthly_averages(closes: &BTreeMap<NaiveDate, f64>, today: NaiveDate) -> Vec<MonthAverage> {
    let mut last_of_month: BTreeMap<(i32, u32), f64> = BTreeMap::new();
    for (day, close) in closes {
        last_of_month.insert((day.year(), day.month()), *close);
    }
    let mut sums = [(0.0, 0u32); 12];
    for (&(year, month), &close) in &last_of_month {
        if (year, month) >= (today.year(), today.month()) {
            continue;
        }
        let before = if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        };
        if let Some(&previous) = last_of_month
            .get(&before)
            .filter(|previous| **previous > 0.0)
        {
            let slot = &mut sums[month as usize - 1];
            slot.0 += (close / previous - 1.0) * 100.0;
            slot.1 += 1;
        }
    }
    sums.iter()
        .enumerate()
        .map(|(index, (sum, count))| MonthAverage {
            month: index as u32 + 1,
            pct: (*count > 0).then(|| sum / f64::from(*count)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Daily candles going straight from one price to the next, ten days each.
    fn swings(prices: &[f64]) -> Vec<Candle> {
        let mut closes = vec![prices[0]];
        for pair in prices.windows(2) {
            closes.extend((1..=10).map(|k| pair[0] + (pair[1] - pair[0]) * f64::from(k) / 10.0));
        }
        closes
            .iter()
            .enumerate()
            .map(|(index, &close)| Candle {
                t: index as i64 * 86_400,
                o: close,
                h: close,
                l: close,
                c: close,
                v: 0.0,
            })
            .collect()
    }

    #[test]
    fn finds_the_levels_around_the_last_close() {
        // Two tops near 120, two bottoms near 90 and 80, and a last close at 100.
        let candles = swings(&[100.0, 120.0, 90.0, 121.0, 80.0, 100.0]);
        let found = levels(&candles, Some(2.0));
        assert_eq!(
            found.resistances,
            [Level {
                price: 120.5,
                touches: 2,
                last: 30 * 86_400
            }]
        );
        let supports: Vec<f64> = found.supports.iter().map(|level| level.price).collect();
        assert_eq!(supports, [90.0, 80.0]);
        // A steady rise never turns.
        assert_eq!(levels(&swings(&[50.0, 60.0]), None), Levels::default());
        assert_eq!(levels(&[], None), Levels::default());
    }

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    fn near(left: f64, right: f64, tolerance: f64) -> bool {
        (left - right).abs() < tolerance
    }

    fn card<'a>(cards: &'a [Performance], label: &str) -> &'a Performance {
        cards.iter().find(|card| card.label == label).unwrap()
    }

    #[test]
    fn performances_start_at_the_last_close_on_or_before_the_date() {
        let closes: BTreeMap<NaiveDate, f64> = [
            (day(2023, 11, 30), 100.0),
            (day(2025, 11, 28), 120.0),
            (day(2026, 11, 27), 144.0),
            (day(2026, 11, 30), 144.0),
        ]
        .into();
        let cards = performances(&closes);
        assert_eq!(cards.len(), 8);

        let year = card(&cards, "1 an");
        assert_eq!(year.start_day, Some(day(2025, 11, 28)));
        assert!(near(year.pct.unwrap(), 20.0, 1e-9));
        assert!(year.per_year_pct.is_none());

        let three = card(&cards, "3 ans");
        assert_eq!(three.start_day, Some(day(2023, 11, 30)));
        assert!(near(three.pct.unwrap(), 44.0, 1e-9));
        assert!(near(three.per_year_pct.unwrap(), 12.9243, 1e-4));

        let five = card(&cards, "5 ans");
        assert!(five.pct.is_none() && five.start_day.is_none());
        assert!(five.closes.is_empty());

        let week = card(&cards, "1 semaine");
        assert_eq!(week.start_day, Some(day(2025, 11, 28)));
        assert!(near(week.pct.unwrap(), 20.0, 1e-9));
    }

    #[test]
    fn the_year_to_date_starts_at_the_last_close_of_the_previous_year() {
        let closes: BTreeMap<NaiveDate, f64> = [
            (day(2025, 12, 30), 100.0),
            (day(2026, 1, 2), 105.0),
            (day(2026, 11, 30), 110.0),
        ]
        .into();
        let cards = performances(&closes);
        let year_start = card(&cards, "Depuis le 1er janvier");
        assert_eq!(year_start.start_day, Some(day(2025, 12, 30)));
        assert!(near(year_start.pct.unwrap(), 10.0, 1e-9));
        assert_eq!(year_start.closes.len(), 3);
        assert!(performances(&BTreeMap::new()).is_empty());
    }

    #[test]
    fn a_score_gives_its_reading() {
        assert_eq!(reading(5), ("Haussier", "pos"));
        assert_eq!(reading(3), ("Haussier", "pos"));
        assert_eq!(reading(2), ("Plutôt haussier", "pos"));
        assert_eq!(reading(0), ("Neutre", "warn"));
        assert_eq!(reading(-2), ("Plutôt baissier", "neg"));
        assert_eq!(reading(-4), ("Baissier", "neg"));
    }

    fn hour(hours: i64, price: f64) -> Candle {
        Candle {
            t: hours * 3600,
            o: price,
            h: price + 1.0,
            l: price - 1.0,
            c: price + 0.5,
            v: 10.0,
        }
    }

    #[test]
    fn four_hour_candles_are_cut_on_universal_time() {
        let hourly: Vec<Candle> = (0..9).map(|h| hour(h, 10.0 + h as f64)).collect();
        let grouped = four_hours(&hourly);
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped[0].t, 0);
        assert_eq!(
            (grouped[0].o, grouped[0].h, grouped[0].l),
            (10.0, 14.0, 9.0)
        );
        assert_eq!((grouped[0].c, grouped[0].v), (13.5, 40.0));
        assert_eq!(grouped[1].t, 4 * 3600);
        assert_eq!(grouped[2].t, 8 * 3600);
        assert_eq!(grouped[2].v, 10.0);
    }

    #[test]
    fn a_rising_series_reads_as_bullish() {
        let candles: Vec<Candle> = (0..260)
            .map(|index| {
                let price = 100.0 * 1.004_f64.powi(index) + (index % 2) as f64 * 0.3;
                Candle {
                    t: i64::from(index) * 86_400,
                    o: price,
                    h: price + 1.0,
                    l: price - 1.0,
                    c: price,
                    v: 1.0,
                }
            })
            .collect();
        let row = timeframe("Jour", &candles);
        assert_eq!(row.unit, "Jour");
        assert_eq!(row.vs_ema20, Some(true));
        assert_eq!(row.vs_sma50, Some(true));
        assert_eq!(row.vs_sma200, Some(true));
        assert!(row.rsi.unwrap() > 55.0);
        assert!(row.score >= 4, "score {}", row.score);
        assert_eq!(row.tone, "pos");
    }

    #[test]
    fn the_values_behind_a_unit_agree_with_its_line() {
        let candles: Vec<Candle> = (0..260)
            .map(|index| {
                let price = 100.0 * 1.004_f64.powi(index) + (index % 2) as f64 * 0.3;
                Candle {
                    t: i64::from(index) * 86_400,
                    o: price,
                    h: price + 1.0,
                    l: price - 1.0,
                    c: price,
                    v: 1.0,
                }
            })
            .collect();
        let row = timeframe("Jour", &candles);
        let values = timeframe_values(&candles);
        let close = values.close.unwrap();
        assert!(close > values.ema20.unwrap() && close > values.sma50.unwrap());
        assert!(close > values.sma200.unwrap());
        assert_eq!(values.rsi.map(f64::round), row.rsi);
        assert_eq!(values.stoch_k.map(f64::round), row.stoch_k);
        let rising = values.histogram.unwrap() >= values.histogram_before.unwrap();
        assert_eq!(Some(rising), row.macd_rising);
        // Nothing is known about an empty unit.
        assert_eq!(timeframe_values(&[]), TimeframeValues::default());
    }
    #[test]
    fn a_short_series_has_no_average_to_compare_with() {
        let candles: Vec<Candle> = (0..30).map(|h| hour(h * 24, 10.0)).collect();
        let row = timeframe("Hebdo", &candles);
        assert_eq!(row.vs_sma200, None);
        assert_eq!(row.vs_sma50, None);
        assert!(row.vs_ema20.is_some());
        let empty = timeframe("1 heure", &[]);
        assert_eq!((empty.score, empty.reading), (0, "Neutre"));
    }

    /// A close every calendar day of 2018 to 2025: 100, except 110 on 30 June.
    fn flat_years() -> BTreeMap<NaiveDate, f64> {
        let mut closes = BTreeMap::new();
        let mut current = day(2018, 1, 1);
        while current <= day(2025, 12, 31) {
            let value = if (current.month(), current.day()) == (6, 30) {
                110.0
            } else {
                100.0
            };
            closes.insert(current, value);
            current = current.succ_opt().unwrap();
        }
        closes
    }

    #[test]
    fn seasonality_over_eight_years() {
        let season = seasonality(&flat_years(), (6, 1), (6, 30), day(2026, 5, 1)).unwrap();
        assert_eq!(season.title, "Du 01/06 au 30/06, historiquement");
        assert_eq!((season.up, season.total), (8, 8));
        assert_eq!(season.years.len(), 8);
        assert!(season.years.iter().all(|year| near(year.pct, 10.0, 1e-9)));
        assert!(near(season.mean_pct, 10.0, 1e-9));
        assert!(near(season.trough_pct, 0.0, 1e-9));
        assert_eq!((season.last10_up, season.last10_total), (8, 8));
        assert!(near(season.last10_pct, 10.0, 1e-9));
        assert_eq!(season.path.len(), 30);
        for point in &season.path[..=28] {
            assert!(near(point.mean, 0.0, 1e-9), "k = {}", point.k);
        }
        assert!(near(season.path[29].mean, 10.0, 1e-9));
        assert!(near(season.path[29].p25, 10.0, 1e-9));
        assert!(near(season.path[29].p75, 10.0, 1e-9));
    }

    #[test]
    fn seasonality_needs_five_complete_years() {
        assert!(seasonality(&flat_years(), (6, 1), (6, 30), day(2021, 5, 1)).is_none());
    }

    #[test]
    fn the_window_may_pass_from_one_year_to_the_next() {
        let (start, end) = season_window(day(2026, 12, 15));
        assert_eq!((start, end), ((12, 15), (1, 14)));
        let season = seasonality(&flat_years(), start, end, day(2026, 12, 15)).unwrap();
        assert_eq!(season.title, "Du 15/12 au 14/01, historiquement");
        // 2018-12-15 to 2019-01-14 up to 2024-12-15 to 2025-01-14.
        assert_eq!(season.total, 7);
        assert_eq!(season.path.len(), 31);
    }

    #[test]
    fn percentiles_interpolate_between_the_two_nearest_ranks() {
        let values = [1.0, 2.0, 3.0, 4.0];
        assert!(near(percentile(&values, 0.25), 1.75, 1e-12));
        assert!(near(percentile(&values, 0.75), 3.25, 1e-12));
        assert_eq!(percentile(&[5.0], 0.25), 5.0);
    }

    #[test]
    fn monthly_averages_leave_out_the_month_in_progress() {
        let months = monthly_averages(&flat_years(), day(2025, 6, 10));
        // June: 100 to 110 each year before 2025 (7 years); July falls back.
        assert!(near(months[5].pct.unwrap(), 10.0, 1e-9));
        assert!(near(
            months[6].pct.unwrap(),
            (100.0 / 110.0 - 1.0) * 100.0,
            1e-9
        ));
        assert!(near(months[0].pct.unwrap(), 0.0, 1e-9));
        assert_eq!(months.len(), 12);
    }
}
