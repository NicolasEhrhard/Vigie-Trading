//! Rules of the Bilan view (§ 6.1): money invested, gains by day and month, annual
//! return, comparison with an index and allocation.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, NaiveDate, Weekday};
use chrono_tz::Europe::Paris;
use serde::Serialize;

use crate::domain::classify::Kind;
use crate::domain::perf::{self, end_of_day, first_operation_if_empty, Gain, Holding};
use crate::domain::positions::{position, Movement};

const SECONDS_PER_YEAR: f64 = 31_536_000.0;
const YEAR_SECONDS: i64 = 365 * 86_400;
const RATE_LOW: f64 = -0.9999;
const RATE_HIGH: f64 = 10.0;
const BISECTIONS: usize = 200;
const GROUPS_SHOWN: usize = 7;
pub const OTHERS: &str = "Autres";
pub const NEEDS_A_YEAR: &str = "Il faut au moins un an d'historique.";

const NOTHING: Gain = Gain {
    gain: 0.0,
    pct: None,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurvePoint {
    pub day: NaiveDate,
    pub value: f64,
    pub invested: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayGain {
    pub day: NaiveDate,
    pub gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonthGain {
    pub month: u32,
    pub gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub label: String,
    pub value: f64,
    pub pct: f64,
}

/// Paris calendar day of a unix time.
pub fn paris_day(ts: i64) -> Option<NaiveDate> {
    Some(
        DateTime::from_timestamp(ts, 0)?
            .with_timezone(&Paris)
            .date_naive(),
    )
}

fn movements(holdings: &[Holding]) -> impl Iterator<Item = &Movement> {
    holdings.iter().flat_map(|holding| &holding.movements)
}

/// Money flowing into the account: a purchase counts positive, a sale negative.
fn invested_flow(movement: &Movement) -> Option<f64> {
    match movement.kind {
        Kind::Buy => Some(movement.amount),
        Kind::Sell => Some(-movement.amount),
        Kind::Dividend | Kind::Ignore => None,
    }
}

/// Net money invested at the end of `day` (a). Dividends do not count.
pub fn invested_at(holdings: &[Holding], day: NaiveDate) -> f64 {
    let end = end_of_day(day);
    movements(holdings)
        .filter(|movement| movement.ts <= end)
        .filter_map(invested_flow)
        .sum()
}

/// Trading days from the day of the first operation up to yesterday, then today (b).
pub fn curve_days(holdings: &[Holding], today: NaiveDate) -> Vec<NaiveDate> {
    let Some(first) = movements(holdings)
        .map(|movement| movement.ts)
        .min()
        .and_then(paris_day)
    else {
        return Vec::new();
    };
    let mut days: Vec<NaiveDate> = Vec::new();
    if first < today {
        days.extend(perf::trading_days(holdings).range(first..today));
    }
    days.push(today);
    days
}

/// Value and money invested of each day of `curve_days`; today has the value of now.
pub fn curve(holdings: &[Holding], today: NaiveDate, value_now: f64) -> Vec<CurvePoint> {
    let mut flows: Vec<(i64, f64)> = movements(holdings)
        .filter_map(|movement| Some((movement.ts, invested_flow(movement)?)))
        .collect();
    flows.sort_by_key(|(ts, _)| *ts);
    let (mut next, mut invested) = (0, 0.0);
    curve_days(holdings, today)
        .into_iter()
        .map(|day| {
            let end = end_of_day(day);
            while next < flows.len() && flows[next].0 <= end {
                invested += flows[next].1;
                next += 1;
            }
            CurvePoint {
                day,
                value: if day == today {
                    value_now
                } else {
                    perf::value_at(holdings, day)
                },
                invested,
            }
        })
        .collect()
}

fn held_nothing(holdings: &[Holding], at: i64) -> bool {
    holdings
        .iter()
        .all(|holding| position(holding.movements.iter().take_while(|m| m.ts <= at)).qty == 0.0)
}

/// Gain of a stretch that starts at the close `start` (the one of `previous`, a trading
/// day) and ends at `end`. `None` when nothing was held and nothing happened.
fn stretch_gain(
    holdings: &[Holding],
    previous: Option<NaiveDate>,
    start: i64,
    end: i64,
    value: f64,
    to_now: bool,
) -> Option<Gain> {
    if held_nothing(holdings, start) {
        // As on the main screen: the percentage must not compare the gain with nothing.
        return match first_operation_if_empty(holdings, start) {
            Some(first) if first <= end => Some(perf::gain(holdings, first - 1, 0.0, end, value)),
            _ => None,
        };
    }
    // Something was held, but no close is known before: the starting value is unknown.
    let previous = previous?;
    let before = if to_now {
        perf::value_before_now(holdings, previous)
    } else {
        perf::value_at(holdings, previous)
    };
    Some(perf::gain(holdings, start, before, end, value))
}

fn is_weekday(day: NaiveDate) -> bool {
    !matches!(day.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Gain of each trading day of `year`, today included (c).
pub fn day_gains(
    holdings: &[Holding],
    year: i32,
    today: NaiveDate,
    now: i64,
    value_now: f64,
) -> Vec<DayGain> {
    let trading = perf::trading_days(holdings);
    let mut days: Vec<NaiveDate> = trading
        .iter()
        .copied()
        .filter(|day| day.year() == year && *day < today)
        .collect();
    if today.year() == year && (trading.contains(&today) || is_weekday(today)) {
        days.push(today);
    }
    days.into_iter()
        .filter_map(|day| {
            let previous = trading.range(..day).next_back().copied();
            let start =
                previous.map_or_else(|| end_of_day(day.pred_opt().unwrap_or(day)), end_of_day);
            let (end, value) = if day == today {
                (now, value_now)
            } else {
                (end_of_day(day), perf::value_at(holdings, day))
            };
            let result = stretch_gain(holdings, previous, start, end, value, day == today)?;
            Some(DayGain {
                day,
                gain: result.gain,
                pct: result.pct,
            })
        })
        .collect()
}

/// Gain from the close before `from` to the close of the last trading day not after `to`;
/// to now when `to` is not over yet (d).
pub fn range_gain(
    holdings: &[Holding],
    trading: &BTreeSet<NaiveDate>,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
    now: i64,
    value_now: f64,
) -> Gain {
    let previous = trading.range(..from).next_back().copied();
    let start = previous.map_or_else(|| end_of_day(from.pred_opt().unwrap_or(from)), end_of_day);
    let (end, value) = if to >= today {
        (now, value_now)
    } else {
        match trading.range(..=to).next_back() {
            Some(day) => (end_of_day(*day), perf::value_at(holdings, *day)),
            None => return NOTHING,
        }
    };
    stretch_gain(holdings, previous, start, end, value, to >= today).unwrap_or(NOTHING)
}

/// Gain of each month of `year`, from January to the current month (d).
pub fn month_gains(
    holdings: &[Holding],
    year: i32,
    today: NaiveDate,
    now: i64,
    value_now: f64,
) -> Vec<MonthGain> {
    let last_month = match year.cmp(&today.year()) {
        std::cmp::Ordering::Less => 12,
        std::cmp::Ordering::Equal => today.month(),
        std::cmp::Ordering::Greater => 0,
    };
    let trading = perf::trading_days(holdings);
    (1..=last_month)
        .filter_map(|month| {
            let first = NaiveDate::from_ymd_opt(year, month, 1)?;
            let last = if month == 12 {
                NaiveDate::from_ymd_opt(year, 12, 31)?
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1)?.pred_opt()?
            };
            let result = range_gain(holdings, &trading, first, last, today, now, value_now);
            Some(MonthGain {
                month,
                gain: result.gain,
                pct: result.pct,
            })
        })
        .collect()
}

/// Annual rate of return solving `sum c * (1 + r)^((end - t) / one year) = 0`, the last flow
/// being the final value (e). `flows` are `(unix seconds, amount)`.
pub fn irr(flows: &[(i64, f64)]) -> Option<f64> {
    let end = flows.iter().map(|(t, _)| *t).max()?;
    let balance = |rate: f64| -> f64 {
        flows
            .iter()
            .map(|(t, c)| c * (1.0 + rate).powf((end - t) as f64 / SECONDS_PER_YEAR))
            .sum()
    };
    let (mut low, mut high) = (RATE_LOW, RATE_HIGH);
    let mut at_low = balance(low);
    let at_high = balance(high);
    if !(at_low.is_finite() && at_high.is_finite()) || at_low * at_high > 0.0 {
        return None;
    }
    for _ in 0..BISECTIONS {
        let middle = (low + high) / 2.0;
        let at_middle = balance(middle);
        if at_low * at_middle <= 0.0 {
            high = middle;
        } else {
            low = middle;
            at_low = at_middle;
        }
    }
    Some((low + high) / 2.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnnualReturn {
    /// In percent.
    pub rate: Option<f64>,
    pub note: Option<&'static str>,
}

/// The average annual return since the first operation, with the dates of every flow.
pub fn annual_return(holdings: &[Holding], now: i64, value_now: f64) -> AnnualReturn {
    let Some(first) = movements(holdings).map(|movement| movement.ts).min() else {
        return AnnualReturn {
            rate: None,
            note: None,
        };
    };
    if now - first < YEAR_SECONDS {
        return AnnualReturn {
            rate: None,
            note: Some(NEEDS_A_YEAR),
        };
    }
    let mut flows: Vec<(i64, f64)> = movements(holdings)
        .filter_map(|movement| match movement.kind {
            Kind::Buy => Some((movement.ts, -movement.amount)),
            Kind::Sell | Kind::Dividend => Some((movement.ts, movement.amount)),
            Kind::Ignore => None,
        })
        .collect();
    flows.push((now, value_now));
    AnnualReturn {
        rate: irr(&flows).map(|rate| rate * 100.0),
        note: None,
    }
}

/// What the same money would be worth if it had followed the index (f), on each of `days`.
/// `operations` are in date order; `closes` are the daily closes of the index.
pub fn benchmark(
    operations: &[Movement],
    days: &[NaiveDate],
    closes: &BTreeMap<NaiveDate, f64>,
) -> Vec<(NaiveDate, f64)> {
    let oldest = closes.values().next().copied();
    // Parts bought or sold; they may become negative, which is not corrected.
    let trades: Vec<(i64, f64)> = operations
        .iter()
        .filter_map(|movement| {
            let sign = match movement.kind {
                Kind::Buy => 1.0,
                Kind::Sell => -1.0,
                Kind::Dividend | Kind::Ignore => return None,
            };
            let day = paris_day(movement.ts)?;
            // An operation older than the index history uses its first close.
            let price = closes
                .range(..=day)
                .next_back()
                .map(|(_, close)| *close)
                .or(oldest)?;
            (price > 0.0).then(|| (movement.ts, sign * movement.amount / price))
        })
        .collect();
    let (mut next, mut parts) = (0, 0.0);
    days.iter()
        .filter_map(|day| {
            let end = end_of_day(*day);
            while next < trades.len() && trades[next].0 <= end {
                parts += trades[next].1;
                next += 1;
            }
            let (_, close) = closes.range(..=*day).next_back()?;
            Some((*day, parts * close))
        })
        .collect()
}

/// Adds up the values by label, largest first, and keeps the 6 largest groups when there
/// are more than 7: the others are gathered in « Autres », always last (g).
pub fn group(values: Vec<(String, f64)>) -> Vec<Group> {
    shares(values, GROUPS_SHOWN)
}

/// The same without folding the smallest into « Autres ».
pub fn group_all(values: Vec<(String, f64)>) -> Vec<Group> {
    shares(values, usize::MAX)
}

fn shares(values: Vec<(String, f64)>, shown: usize) -> Vec<Group> {
    let mut totals: BTreeMap<String, f64> = BTreeMap::new();
    for (label, value) in values {
        *totals.entry(label).or_default() += value;
    }
    let total: f64 = totals.values().sum();
    let mut groups: Vec<(String, f64)> = totals.into_iter().collect();
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    if groups.len() > shown {
        let rest: f64 = groups.split_off(shown - 1).iter().map(|g| g.1).sum();
        match groups.iter_mut().find(|(label, _)| label == OTHERS) {
            Some(others) => others.1 += rest,
            None => groups.push((OTHERS.to_owned(), rest)),
        }
    }
    groups
        .into_iter()
        .map(|(label, value)| Group {
            label,
            value,
            pct: if total > 0.0 {
                value / total * 100.0
            } else {
                0.0
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, number).unwrap()
    }

    fn movement(ts: i64, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts,
            kind,
            shares,
            amount,
        }
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-6
    }

    /// J1 = 2026-01-30: buy 10 for 1001, close 100. J2 = 2026-02-02: close 110.
    /// J3 = 2026-02-27: sale of 5 for 599, dividend of 10, close 120.
    fn example() -> Vec<Holding> {
        let first = end_of_day(day(1, 30)) - 3600;
        let last = end_of_day(day(2, 27));
        vec![Holding {
            movements: vec![
                movement(first, Kind::Buy, 10.0, 1001.0),
                movement(last, Kind::Sell, 5.0, 599.0),
                movement(last, Kind::Dividend, 0.0, 10.0),
            ],
            closes: BTreeMap::from([(day(1, 30), 100.0), (day(2, 2), 110.0), (day(2, 27), 120.0)]),
            spread: 0.0,
        }]
    }

    fn today() -> NaiveDate {
        day(3, 10)
    }

    #[test]
    fn money_invested_follows_purchases_and_sales() {
        let holdings = example();
        assert!(near(invested_at(&holdings, day(1, 30)), 1001.0));
        assert!(near(invested_at(&holdings, day(2, 2)), 1001.0));
        assert!(near(invested_at(&holdings, day(2, 27)), 402.0));
    }

    #[test]
    fn the_curve_ends_with_today() {
        let holdings = example();
        let points = curve(&holdings, today(), 600.0);
        let shown: Vec<(NaiveDate, f64, f64)> = points
            .iter()
            .map(|point| (point.day, point.value, point.invested))
            .collect();
        assert_eq!(
            shown,
            [
                (day(1, 30), 1000.0, 1001.0),
                (day(2, 2), 1100.0, 1001.0),
                (day(2, 27), 600.0, 402.0),
                (today(), 600.0, 402.0),
            ]
        );
    }

    #[test]
    fn gain_of_each_day() {
        let holdings = example();
        let now = end_of_day(today());
        let days = day_gains(&holdings, 2026, today(), now, 600.0);
        let gain_of = |wanted: NaiveDate| days.iter().find(|d| d.day == wanted).unwrap().gain;
        assert!(near(gain_of(day(2, 2)), 100.0));
        assert!(near(gain_of(day(2, 27)), 109.0));
        // Bought during that day: the gain starts at the purchase.
        assert!(near(gain_of(day(1, 30)), -1.0));
    }

    #[test]
    fn gain_of_each_month() {
        let holdings = example();
        let now = end_of_day(today());
        let months = month_gains(&holdings, 2026, today(), now, 600.0);
        assert_eq!(months.len(), 3);
        assert!(near(months[0].gain, -1.0), "{:?}", months[0]);
        assert!(near(months[1].gain, 209.0), "{:?}", months[1]);
        // Nothing happened in March.
        assert!(near(months[2].gain, 0.0), "{:?}", months[2]);
    }

    #[test]
    fn a_year_that_has_not_begun_has_no_month() {
        let holdings = example();
        assert!(month_gains(&holdings, 2027, today(), end_of_day(today()), 600.0).is_empty());
    }

    #[test]
    fn annual_rate_of_return() {
        let t0 = 1_700_000_000;
        let year = 365 * 86_400;
        let simple = irr(&[(t0, -1000.0), (t0 + year, 1100.0)]).unwrap();
        assert!(near(simple, 0.10), "{simple}");
        let two = irr(&[(t0, -1000.0), (t0 + year, -1000.0), (t0 + 2 * year, 2310.0)]).unwrap();
        assert!(near(two, 0.10), "{two}");
        assert_eq!(irr(&[(t0, 1000.0)]), None);
    }

    #[test]
    fn the_return_needs_a_year_of_history() {
        let holdings = example();
        let now = end_of_day(today());
        let result = annual_return(&holdings, now, 600.0);
        assert_eq!(result.rate, None);
        assert_eq!(result.note, Some(NEEDS_A_YEAR));
        let much_later = end_of_day(day(3, 10)) + 2 * YEAR_SECONDS;
        assert!(annual_return(&holdings, much_later, 600.0).note.is_none());
    }

    #[test]
    fn the_same_money_placed_on_an_index() {
        let (first, second, third) = (day(3, 2), day(3, 3), day(3, 4));
        let at = |day: NaiveDate| end_of_day(day) - 3600;
        let operations = [
            movement(at(first), Kind::Buy, 0.0, 1000.0),
            movement(at(second), Kind::Buy, 0.0, 500.0),
            movement(at(third), Kind::Sell, 0.0, 280.0),
        ];
        let closes = BTreeMap::from([(first, 100.0), (second, 125.0), (third, 140.0)]);
        // 10 + 4 - 2 parts, worth 140 each.
        let values = benchmark(&operations, &[third], &closes);
        assert_eq!(values.len(), 1);
        assert!(near(values[0].1, 1680.0), "{values:?}");
        // No point before the first close of the index.
        assert!(benchmark(&operations, &[day(3, 1)], &closes).is_empty());
    }

    #[test]
    fn nine_groups_become_seven() {
        let values = (1..=9)
            .map(|value| (format!("Groupe {value}"), f64::from(value)))
            .collect();
        let groups = group(values);
        assert_eq!(groups.len(), 7);
        assert_eq!(groups[0].value, 9.0);
        let last = groups.last().unwrap();
        assert_eq!(last.label, OTHERS);
        assert!(near(last.value, 6.0));
        assert!(near(last.pct, 6.0 / 45.0 * 100.0));
    }

    #[test]
    fn groups_with_the_same_label_are_added_up() {
        let groups = group(vec![
            ("A".into(), 1.0),
            ("B".into(), 5.0),
            ("A".into(), 6.0),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "A");
        assert!(near(groups[0].value, 7.0));
    }
}
