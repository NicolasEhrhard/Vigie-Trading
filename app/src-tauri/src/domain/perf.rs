//! Value of the portfolio (§ 6.3) and gains by period (§ 6.4).

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, TimeZone};
use chrono_tz::Europe::Paris;
use serde::Serialize;

use crate::domain::classify::Kind;
use crate::domain::positions::{position, Movement};

/// One instrument in one account.
#[derive(Debug, Clone, Default)]
pub struct Holding {
    /// In date order.
    pub movements: Vec<Movement>,
    /// Daily Trade Republic closes, by Paris day.
    pub closes: BTreeMap<NaiveDate, f64>,
    /// Euros per share between the value of a share now and the side the closes follow;
    /// zero without a price now.
    pub spread: f64,
}

impl Holding {
    /// Value at the close of `day`; zero when nothing is held or no close is known yet.
    pub fn value_at(&self, day: NaiveDate) -> f64 {
        let end = end_of_day(day);
        let qty = position(self.movements.iter().take_while(|m| m.ts <= end)).qty;
        let close = self.closes.range(..=day).next_back();
        close.map_or(0.0, |(_, close)| qty * close)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gain {
    pub gain: f64,
    /// In percent; absent when there is nothing to compare the gain with.
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeriodGain {
    pub label: &'static str,
    pub gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pct: Option<f64>,
}

/// Last second of a Paris day.
pub fn end_of_day(day: NaiveDate) -> i64 {
    let next = day.succ_opt().unwrap_or(day);
    Paris
        .from_local_datetime(&next.and_time(NaiveTime::MIN))
        .earliest()
        .map_or(i64::MAX, |date| date.timestamp() - 1)
}

pub fn value_at(holdings: &[Holding], day: NaiveDate) -> f64 {
    holdings.iter().map(|holding| holding.value_at(day)).sum()
}

/// The value a gain up to now starts from: the one at the close of `day`, on the side of the
/// value of now. Only the shares held since then are moved: one bought later is compared
/// with what was paid, one sold since with what it was sold for.
pub fn value_before_now(holdings: &[Holding], day: NaiveDate) -> f64 {
    let end = end_of_day(day);
    holdings
        .iter()
        .filter(|holding| holding.closes.range(..=day).next_back().is_some())
        .map(|holding| {
            let then = position(holding.movements.iter().take_while(|m| m.ts <= end)).qty;
            let now = position(holding.movements.iter()).qty;
            holding.value_at(day) + holding.spread * then.min(now)
        })
        .sum()
}

/// Days with a close for at least one instrument.
pub fn trading_days(holdings: &[Holding]) -> BTreeSet<NaiveDate> {
    holdings
        .iter()
        .flat_map(|holding| holding.closes.keys().copied())
        .collect()
}

/// Gain over `]t0, t1]`, with the modified Dietz percentage.
pub fn gain(holdings: &[Holding], t0: i64, v0: f64, t1: i64, v1: f64) -> Gain {
    let (mut flows, mut weighted, mut dividends) = (0.0, 0.0, 0.0);
    let span = (t1 - t0) as f64;
    for movement in holdings.iter().flat_map(|holding| &holding.movements) {
        if movement.ts <= t0 || movement.ts > t1 {
            continue;
        }
        let flow = match movement.kind {
            Kind::Buy => movement.amount,
            Kind::Sell => -movement.amount,
            Kind::Dividend => {
                dividends += movement.amount;
                continue;
            }
            Kind::Ignore => continue,
        };
        flows += flow;
        if span > 0.0 {
            weighted += (t1 - movement.ts) as f64 / span * flow;
        }
    }
    let gain = v1 - v0 - flows + dividends;
    let base = v0 + weighted;
    Gain {
        gain,
        pct: (base > 1e-9).then(|| gain / base * 100.0),
    }
}

/// The same gain compared, as Trade Republic does, with the money put in whatever its
/// dates: the starting value, plus purchases, minus sales and dividends. That is `v1`
/// minus the gain.
fn on_money_put_in(value: Gain, v1: f64) -> Gain {
    let base = v1 - value.gain;
    Gain {
        pct: (base > 1e-9).then(|| value.gain / base * 100.0),
        ..value
    }
}

/// When nothing was held at `start`, the time of the first operation after it.
pub(crate) fn first_operation_if_empty(holdings: &[Holding], start: i64) -> Option<i64> {
    let empty = holdings
        .iter()
        .all(|holding| position(holding.movements.iter().take_while(|m| m.ts <= start)).qty == 0.0);
    if !empty {
        return None;
    }
    holdings
        .iter()
        .flat_map(|holding| holding.movements.iter().map(|m| m.ts))
        .filter(|ts| *ts > start)
        .min()
}

/// The day whose close a period starting after `limit` is measured from: the last trading
/// day not after it.
pub fn start_day(days: &BTreeSet<NaiveDate>, limit: NaiveDate) -> NaiveDate {
    days.range(..=limit).next_back().copied().unwrap_or(limit)
}

/// The six periods of the screen, ending now.
pub fn periods(
    holdings: &[Holding],
    today: NaiveDate,
    now: i64,
    value_now: f64,
) -> Vec<PeriodGain> {
    let days = trading_days(holdings);
    let yesterday = today.pred_opt().unwrap_or(today);
    let monday = today
        .checked_sub_days(Days::new(u64::from(today.weekday().num_days_from_monday())))
        .unwrap_or(today);
    let before = |day: NaiveDate| day.pred_opt().unwrap_or(day);
    // Each period starts at the close of the last trading day not after this one. The
    // long ones compare their gain with the money put in.
    let bounds = [
        ("Aujourd'hui", yesterday, false),
        ("Cette semaine", before(monday), false),
        (
            "Ce mois-ci",
            before(today.with_day(1).unwrap_or(today)),
            false,
        ),
        (
            "Depuis le 1er janvier",
            before(NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap_or(today)),
            true,
        ),
        (
            "Sur 1 an",
            today.checked_sub_months(Months::new(12)).unwrap_or(today),
            true,
        ),
    ];
    let mut result: Vec<PeriodGain> = bounds
        .into_iter()
        .map(|(label, limit, long)| {
            let day = start_day(&days, limit);
            let close = end_of_day(day);
            let mut value = match first_operation_if_empty(holdings, close) {
                // Else the percentage would compare the gain with almost nothing.
                Some(first) => gain(holdings, first - 1, 0.0, now, value_now),
                None => gain(
                    holdings,
                    close,
                    value_before_now(holdings, day),
                    now,
                    value_now,
                ),
            };
            if long {
                value = on_money_put_in(value, value_now);
            }
            PeriodGain {
                label,
                gain: value.gain,
                pct: value.pct,
            }
        })
        .collect();
    let first = holdings
        .iter()
        .flat_map(|holding| holding.movements.iter().map(|m| m.ts))
        .min()
        .unwrap_or(now);
    let origin = on_money_put_in(gain(holdings, first - 1, 0.0, now, value_now), value_now);
    result.push(PeriodGain {
        label: "Depuis l'origine",
        gain: origin.gain,
        pct: origin.pct,
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, number).unwrap()
    }

    fn movement(ts: i64, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts,
            kind,
            shares,
            amount,
        }
    }

    /// J1: buy 10 for 1001, close 100. J2: close 110.
    /// J3: sale of 5 for 599, dividend of 10, close 120.
    fn example() -> Vec<Holding> {
        let first = end_of_day(day(2)) - 3600;
        let last = end_of_day(day(4));
        vec![Holding {
            movements: vec![
                movement(first, Kind::Buy, 10.0, 1001.0),
                movement(last, Kind::Sell, 5.0, 599.0),
                movement(last, Kind::Dividend, 0.0, 10.0),
            ],
            closes: BTreeMap::from([(day(2), 100.0), (day(3), 110.0), (day(4), 120.0)]),
            spread: 0.0,
        }]
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    #[test]
    fn gain_from_one_close_to_another() {
        let holdings = example();
        let result = gain(
            &holdings,
            end_of_day(day(2)),
            value_at(&holdings, day(2)),
            end_of_day(day(4)),
            value_at(&holdings, day(4)),
        );
        assert!(near(result.gain, 209.0), "{result:?}");
        assert!(near(result.pct.unwrap(), 20.90), "{result:?}");
    }

    #[test]
    fn gain_since_the_origin() {
        let holdings = example();
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        let origin = all.last().unwrap();
        assert_eq!(origin.label, "Depuis l'origine");
        assert!(near(origin.gain, 208.0), "{origin:?}");
    }

    #[test]
    fn periods_start_at_the_previous_close() {
        let holdings = example();
        // Wednesday 4 November: "today" starts at the close of the 3rd.
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        let labels: Vec<&str> = all.iter().map(|p| p.label).collect();
        assert_eq!(
            labels,
            [
                "Aujourd'hui",
                "Cette semaine",
                "Ce mois-ci",
                "Depuis le 1er janvier",
                "Sur 1 an",
                "Depuis l'origine"
            ]
        );
        // 600 - 1100 + 599 + 10
        assert!(near(all[0].gain, 109.0), "{:?}", all[0]);
        // Nothing was held before the first buy.
        assert!(near(all[2].gain, 208.0), "{:?}", all[2]);
    }

    #[test]
    fn a_period_with_nothing_held_starts_at_the_first_operation() {
        let holdings = example();
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        let origin = all.last().unwrap();
        // This month, this year and one year all began before the first buy.
        for period in &all[2..5] {
            assert!(near(period.gain, origin.gain), "{period:?}");
        }
        for period in &all[3..5] {
            assert!(near(period.pct.unwrap(), origin.pct.unwrap()), "{period:?}");
        }
    }

    #[test]
    fn long_periods_compare_the_gain_with_the_money_put_in() {
        let holdings = example();
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        // 208 for 1001 paid, less 599 sold and a dividend of 10.
        for period in &all[3..] {
            assert!(
                near(period.pct.unwrap(), 208.0 / 392.0 * 100.0),
                "{period:?}"
            );
        }
        // The shorter ones still weigh each operation by its date: nearly all the
        // time was spent with 1001 invested.
        let month = all[2].pct.unwrap();
        assert!(month > 20.0 && month < 21.0, "{month}");
    }

    #[test]
    fn a_long_period_starting_with_shares_counts_their_value() {
        let mut holdings = example();
        // Held since the year before, at a close of 90.
        let last_year = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        holdings[0].closes.insert(last_year, 90.0);
        holdings[0].movements.insert(
            0,
            movement(end_of_day(last_year) - 3600, Kind::Buy, 10.0, 800.0),
        );
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        // 15 x 120 - 900 - 1001 + 599 + 10, over 900 + 1001 - 599 - 10.
        assert!(near(all[3].gain, 508.0), "{:?}", all[3]);
        assert!(
            near(all[3].pct.unwrap(), 508.0 / 1292.0 * 100.0),
            "{:?}",
            all[3]
        );
    }

    #[test]
    fn no_percentage_once_all_the_money_put_in_came_back() {
        let mut holdings = example();
        holdings[0].movements[1].amount = 1200.0;
        let end = end_of_day(day(4));
        let all = periods(&holdings, day(4), end, value_at(&holdings, day(4)));
        assert_eq!(all.last().unwrap().pct, None);
    }

    #[test]
    fn no_percentage_without_a_base() {
        let result = gain(&[], 0, 0.0, 10, 0.0);
        assert_eq!(result.pct, None);
    }

    #[test]
    fn a_day_ends_at_midnight_in_paris() {
        let last = chrono::Utc
            .with_ymd_and_hms(2026, 11, 4, 22, 59, 59)
            .unwrap();
        assert_eq!(end_of_day(day(4)), last.timestamp());
    }
}
