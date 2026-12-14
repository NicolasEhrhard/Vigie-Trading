//! Where the price could be in twelve months, computed from what exists: what it did over
//! every past twelve months, and what analysts aim at. Nothing is typed by the user, and
//! neither is a forecast.

use std::collections::BTreeMap;

use chrono::{Months, NaiveDate};
use serde::Serialize;

use crate::domain::mirror::close_at;

/// How far back the past is looked at.
const YEARS_KEPT: u32 = 10;
/// Under this many days of starting points, there is too little past to tell.
const LEAST_DAYS: i64 = 2 * 365;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Past {
    /// Change over twelve months, in percent: one time in ten it was worse.
    pub low: f64,
    /// Half of the time it was better, half worse.
    pub mid: f64,
    /// One time in ten it was better.
    pub high: f64,
    /// Share of the windows that ended lower, from 0 to 1.
    pub down_share: f64,
    /// Years of prices the windows come from.
    pub years: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub price: f64,
    pub change_pct: f64,
    /// What it would change on the line held, in the currency of the price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
}

impl Case {
    /// The case at `change_pct` of `price`, for `value` held.
    pub fn moved(price: f64, change_pct: f64, value: Option<f64>) -> Self {
        Self {
            price: price * (1.0 + change_pct / 100.0),
            change_pct,
            gain: value.map(|value| value * change_pct / 100.0),
        }
    }
}

/// Every twelve months of the last ten years, one starting each trading day. `None` without
/// three years of prices.
pub fn past(closes: &BTreeMap<NaiveDate, f64>) -> Option<Past> {
    let (&last, _) = closes.iter().next_back()?;
    let from = last.checked_sub_months(Months::new(12 * YEARS_KEPT))?;
    let latest_start = last.checked_sub_months(Months::new(12))?;
    if from > latest_start {
        return None;
    }
    let mut first = None;
    let mut changes: Vec<f64> = closes
        .range(from..=latest_start)
        .filter_map(|(&day, &start)| {
            let end = close_at(closes, day.checked_add_months(Months::new(12))?)?;
            if start <= 0.0 {
                return None;
            }
            first.get_or_insert(day);
            Some((end / start - 1.0) * 100.0)
        })
        .collect();
    let first = first?;
    if (latest_start - first).num_days() < LEAST_DAYS {
        return None;
    }
    changes.sort_by(f64::total_cmp);
    let at = |share: f64| changes[(share * (changes.len() - 1) as f64).round() as usize];
    Some(Past {
        low: at(0.1),
        mid: at(0.5),
        high: at(0.9),
        down_share: changes.iter().filter(|change| **change < 0.0).count() as f64
            / changes.len() as f64,
        years: ((last - first).num_days() as f64 / 365.25).round() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Days;

    fn days(count: u64, price: impl Fn(u64) -> f64) -> BTreeMap<NaiveDate, f64> {
        let start: NaiveDate = "2010-01-01".parse().unwrap();
        (0..count)
            .map(|day| (start.checked_add_days(Days::new(day)).unwrap(), price(day)))
            .collect()
    }

    #[test]
    fn tells_what_every_past_year_did() {
        // Grows by the same share each day: every window makes the same.
        let steady = days(5 * 365, |day| 100.0 * 1.1f64.powf(day as f64 / 365.0));
        let found = past(&steady).unwrap();
        assert!((found.low - 10.0).abs() < 0.1, "{}", found.low);
        assert!((found.high - 10.0).abs() < 0.1);
        assert_eq!(found.down_share, 0.0);
        assert_eq!(found.years, 5);
        // Falls all the way.
        let falling = days(4 * 365, |day| 1_000.0 - day as f64 * 0.5);
        let found = past(&falling).unwrap();
        assert!(found.low < found.mid && found.mid < found.high);
        assert_eq!(found.down_share, 1.0);
    }

    #[test]
    fn says_nothing_of_a_short_past() {
        assert_eq!(past(&days(2 * 365, |_| 10.0)), None);
        assert_eq!(past(&BTreeMap::new()), None);
    }

    #[test]
    fn keeps_the_last_ten_years() {
        // Halved long ago, flat since.
        let found = past(&days(
            15 * 365,
            |day| if day < 1_000 { 200.0 } else { 100.0 },
        ))
        .unwrap();
        assert_eq!((found.low, found.high, found.years), (0.0, 0.0, 10));
    }

    #[test]
    fn counts_the_effect_on_the_line() {
        let case = Case::moved(50.0, -20.0, Some(1_000.0));
        assert_eq!((case.price, case.gain), (40.0, Some(-200.0)));
        assert_eq!(Case::moved(50.0, 10.0, None).gain, None);
    }
}
