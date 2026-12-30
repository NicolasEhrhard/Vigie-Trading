//! The risk of a leveraged account (PLAN-17): what it can lose before its broker starts closing,
//! measured against the limits the person set. Pure functions, no database.
//!
//! Everything is in the currency of the account. The view refuses what cannot be added (another
//! currency, a market without a price) before it calls any of this.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate, Weekday};

use super::leverage::Side;

/// The sessions of the year replayed, and the fewest it is worked out from.
pub const YEAR: usize = 250;
pub const FEWEST: usize = 100;
/// The months drawn, their sessions, and the consecutive ones drawn together.
const MONTHS: usize = 1000;
const MONTH: usize = 20;
const BLOCK: usize = 5;
/// Two positions that move together at least this much are almost the same bet.
const SAME_BET: f64 = 0.6;
/// The parts of the capital held as a margin where the plan of defence speaks, in percent.
pub const TIERS: [f64; 3] = [75.0, 90.0, 100.0];

/// A band of the margin of a market: the part of the size between `min` and `max` takes `rate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub min: f64,
    pub max: Option<f64>,
    /// Percent of the exposure.
    pub rate: f64,
}

/// The rate of a size, in percent: each part of it takes the rate of its band. `None` when the
/// bands do not cover it whole.
pub fn rate_of(size: f64, bands: &[Band]) -> Option<f64> {
    if size.is_nan() || size <= 0.0 {
        return None;
    }
    let (mut covered, mut sum) = (0.0, 0.0);
    for band in bands {
        let part = (band.max.unwrap_or(f64::INFINITY).min(size) - band.min).max(0.0);
        covered += part;
        sum += part * band.rate;
    }
    ((covered - size).abs() <= size * 1e-9).then(|| sum / size)
}

/// Where the broker closes a position by itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// What is lost there, from now on.
    pub loss: f64,
    /// Percent of the price.
    pub distance: f64,
}

/// The stop of a position; `None` when the price is already past it.
pub fn stop_of(side: Side, price: f64, stop: f64, exposure: f64) -> Option<Stop> {
    let distance = sign(side) * (price - stop) / price * 100.0;
    (distance > 0.0).then(|| Stop {
        loss: exposure * distance / 100.0,
        distance,
    })
}

fn sign(side: Side) -> f64 {
    match side {
        Side::Buy => 1.0,
        Side::Sell => -1.0,
    }
}

/// An open position, as the calculations see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stake {
    /// The code of its market.
    pub market: String,
    pub side: Side,
    pub exposure: f64,
    pub margin: f64,
    pub stop: Option<Stop>,
}

/// The first move against the positions, in percent, where the capital falls to `part` percent
/// of the margin. `market` moves alone when it is named, else all at once. No stop is counted.
/// Careful on purpose: the margin of a sale grows with the price, the one of a purchase does not
/// shrink, and two opposite positions do not offset each other. `None` when 100 % is not enough.
pub fn breaking_move(
    stakes: &[Stake],
    capital: f64,
    part: f64,
    market: Option<&str>,
) -> Option<f64> {
    let margin: f64 = stakes.iter().map(|stake| stake.margin).sum();
    if margin <= 0.0 {
        return None;
    }
    let moved = || {
        stakes
            .iter()
            .filter(|stake| market.is_none_or(|market| stake.market == market))
    };
    let exposure: f64 = moved().map(|stake| stake.exposure).sum();
    let growing: f64 = moved()
        .filter(|stake| stake.side == Side::Sell)
        .map(|stake| stake.margin)
        .sum();
    let slope = exposure + part / 100.0 * growing;
    let room = capital - part / 100.0 * margin;
    if room <= 0.0 {
        return Some(0.0);
    }
    Some(room / slope * 100.0).filter(|percent| *percent <= 100.0)
}

/// The limits the person set, in percent. Nothing is set until they do.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limits {
    /// The margin over the capital, at most.
    pub margin: Option<f64>,
    /// What every stop would cost over the capital, at most.
    pub all_stops: Option<f64>,
    /// The same for the riskiest position alone.
    pub one_stop: Option<f64>,
    /// The move against every position before the broker starts closing, at least.
    pub movement: Option<f64>,
}

/// What is compared to the limits, in the same percents.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    pub margin: f64,
    /// `None` when no position has a stop.
    pub all_stops: Option<f64>,
    pub one_stop: Option<f64>,
    /// `None` when the threshold is not reached, or when the broker declares none.
    pub movement: Option<f64>,
    pub without_stop: usize,
}

/// `capital` must be positive. `close_out`: the percent of the margin where the broker starts
/// closing.
pub fn measure(stakes: &[Stake], capital: f64, close_out: Option<f64>) -> Measures {
    let losses: Vec<f64> = stakes
        .iter()
        .filter_map(|stake| stake.stop.map(|stop| stop.loss))
        .collect();
    let share = |amount: f64| amount / capital * 100.0;
    Measures {
        margin: share(stakes.iter().map(|stake| stake.margin).sum()),
        all_stops: (!losses.is_empty()).then(|| share(losses.iter().sum())),
        one_stop: losses.iter().copied().reduce(f64::max).map(share),
        movement: close_out.and_then(|part| breaking_move(stakes, capital, part, None)),
        without_stop: stakes.len() - losses.len(),
    }
}

/// How a measure stands against its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// No limit set.
    Unset,
    Kept,
    Over,
    /// Kept by the positions with a stop, but one has none: its loss has no end.
    Unsure,
}

/// The margin, all the stops, one stop, the move: the order of `Limits`.
pub fn judge(measures: &Measures, limits: &Limits) -> [Standing; 4] {
    let at_most = |value: f64, limit: Option<f64>| match limit {
        None => Standing::Unset,
        Some(limit) if value > limit => Standing::Over,
        Some(_) => Standing::Kept,
    };
    let stops = |value: Option<f64>, limit| match at_most(value.unwrap_or(0.0), limit) {
        Standing::Kept if measures.without_stop > 0 => Standing::Unsure,
        other => other,
    };
    [
        at_most(measures.margin, limits.margin),
        stops(measures.all_stops, limits.all_stops),
        stops(measures.one_stop, limits.one_stop),
        match (measures.movement, limits.movement) {
            (_, None) => Standing::Unset,
            (Some(movement), Some(limit)) if movement < limit => Standing::Over,
            _ => Standing::Kept,
        },
    ]
}

/// What would be enough to be over no limit any more: a calculation on the limits of the person,
/// not an advice.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WayBack {
    /// Every position made smaller by this many percent.
    pub reduce: Option<u32>,
    /// Closing any one of these, by their place in the list.
    pub close_one: Vec<usize>,
    /// Closing all of these, when closing one alone is not enough.
    pub close_all: Vec<usize>,
}

impl Stake {
    /// The same position with another size; `kept` is the part of it, 1 for the whole.
    pub fn resized(&self, kept: f64) -> Stake {
        Stake {
            exposure: self.exposure * kept,
            margin: self.margin * kept,
            stop: self.stop.map(|stop| Stop {
                loss: stop.loss * kept,
                ..stop
            }),
            ..self.clone()
        }
    }
}

/// `None` when no limit is exceeded. Closing or reducing leaves the capital as it is: the gain
/// or the loss in progress is already in it.
pub fn way_back(
    stakes: &[Stake],
    capital: f64,
    close_out: Option<f64>,
    limits: &Limits,
) -> Option<WayBack> {
    let over = |stakes: &[Stake]| {
        judge(&measure(stakes, capital, close_out), limits)
            .iter()
            .filter(|standing| **standing == Standing::Over)
            .count()
    };
    if over(stakes) == 0 {
        return None;
    }
    let without = |left: &[usize]| -> Vec<Stake> {
        left.iter().map(|index| stakes[*index].clone()).collect()
    };
    let everything: Vec<usize> = (0..stakes.len()).collect();
    let except = |list: &[usize], gone: usize| -> Vec<usize> {
        list.iter()
            .copied()
            .filter(|index| *index != gone)
            .collect()
    };
    let reduce = (1..100).find(|percent| {
        let kept = 1.0 - f64::from(*percent) / 100.0;
        let reduced: Vec<Stake> = stakes.iter().map(|stake| stake.resized(kept)).collect();
        over(&reduced) == 0
    });
    let close_one: Vec<usize> = if stakes.len() > 1 {
        everything
            .iter()
            .copied()
            .filter(|index| over(&without(&except(&everything, *index))) == 0)
            .collect()
    } else {
        Vec::new()
    };
    let mut close_all = Vec::new();
    if close_one.is_empty() {
        // Each time, the position whose absence leaves the fewest limits exceeded, then the
        // least margin.
        let mut left = everything;
        while left.len() > 1 && over(&without(&left)) > 0 {
            let cost = |gone: usize| {
                let rest = without(&except(&left, gone));
                let margin: f64 = rest.iter().map(|stake| stake.margin).sum();
                (over(&rest), margin)
            };
            let Some(gone) = left.iter().copied().min_by(|a, b| {
                let (a, b) = (cost(*a), cost(*b));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
            }) else {
                break;
            };
            close_all.push(gone);
            left = except(&left, gone);
        }
        if over(&without(&left)) > 0 {
            close_all.clear();
        }
    }
    Some(WayBack {
        reduce,
        close_one,
        close_all,
    })
}

/// The moves of some markets on the same sessions, in percent.
#[derive(Debug, Clone, PartialEq)]
pub struct Year {
    place: HashMap<String, usize>,
    /// One line per session, one move per market.
    days: Vec<Vec<f64>>,
    means: Vec<f64>,
    deviations: Vec<f64>,
}

/// The last sessions that every market has. The moves go from one common session to the next, so
/// that a day one market was closed counts in none, and its move in the next. The weekends are
/// left out: some markets quote a few hours on a Sunday. `None` under `FEWEST` sessions.
pub fn year_of(closes: &HashMap<String, BTreeMap<NaiveDate, f64>>) -> Option<Year> {
    let mut markets: Vec<&String> = closes.keys().collect();
    markets.sort();
    let first = closes.get(*markets.first()?)?;
    let common: Vec<NaiveDate> = first
        .keys()
        .copied()
        .filter(|day| !matches!(day.weekday(), Weekday::Sat | Weekday::Sun))
        .filter(|day| {
            closes
                .values()
                .all(|series| series.get(day).is_some_and(|close| *close > 0.0))
        })
        .collect();
    let mut days: Vec<Vec<f64>> = common
        .windows(2)
        .map(|pair| {
            markets
                .iter()
                .map(|market| {
                    let series = &closes[*market];
                    (series[&pair[1]] / series[&pair[0]] - 1.0) * 100.0
                })
                .collect()
        })
        .collect();
    days.drain(..days.len().saturating_sub(YEAR));
    if days.len() < FEWEST {
        return None;
    }
    let count = days.len() as f64;
    let means: Vec<f64> = (0..markets.len())
        .map(|market| days.iter().map(|day| day[market]).sum::<f64>() / count)
        .collect();
    let deviations = (0..markets.len())
        .map(|market| {
            let square = |day: &Vec<f64>| (day[market] - means[market]).powi(2);
            (days.iter().map(square).sum::<f64>() / count).sqrt()
        })
        .collect();
    Some(Year {
        place: markets
            .into_iter()
            .enumerate()
            .map(|(place, market)| (market.clone(), place))
            .collect(),
        days,
        means,
        deviations,
    })
}

/// The positions of today, replayed on each session of the year, without their stops.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// The mean loss of the worst twentieth of the sessions, and the worst one.
    pub bad_day: f64,
    pub worst_day: f64,
    /// What each position weighs in the bad day, in percent; negative when it softens the
    /// others. Empty when the bad days lose nothing.
    pub shares: Vec<f64>,
    /// The gain or the loss of each session, the oldest first.
    pub days: Vec<f64>,
    /// The sessions at or under this are the worst twentieth.
    pub edge: f64,
}

/// The months that could come.
#[derive(Debug, Clone, PartialEq)]
pub struct Months {
    /// The chance of reaching the threshold where the broker starts closing, in percent.
    pub closing: f64,
    /// The chance that at some point nothing is available any more.
    pub empty: f64,
    /// The capital at each session, today first: 1 month in 20 is under the first figure, 1 in 4
    /// under the second, then the middle, and the same above.
    pub bands: Vec<[f64; 5]>,
}

impl Year {
    pub fn sessions(&self) -> usize {
        self.days.len()
    }

    /// The ordinary move of a session of a market, in percent.
    pub fn ordinary(&self, market: &str) -> Option<f64> {
        let place = self.place.get(market)?;
        Some(self.deviations[*place]).filter(|move_| *move_ > 0.0)
    }

    fn places(&self, stakes: &[Stake]) -> Option<Vec<usize>> {
        stakes
            .iter()
            .map(|stake| self.place.get(&stake.market).copied())
            .collect()
    }

    /// `None` without a position, or when a market is not in the year.
    pub fn replay(&self, stakes: &[Stake]) -> Option<Replay> {
        let places = self.places(stakes)?;
        if stakes.is_empty() {
            return None;
        }
        let gain = |day: &[f64], index: usize| {
            sign(stakes[index].side) * stakes[index].exposure * day[places[index]] / 100.0
        };
        let mut totals: Vec<(f64, &Vec<f64>)> = self
            .days
            .iter()
            .map(|day| ((0..stakes.len()).map(|index| gain(day, index)).sum(), day))
            .collect();
        let days = totals.iter().map(|(total, _)| *total).collect();
        totals.sort_by(|a, b| a.0.total_cmp(&b.0));
        totals.truncate(self.days.len().div_ceil(20));
        let sum: f64 = totals.iter().map(|(total, _)| total).sum();
        Some(Replay {
            bad_day: (-sum / totals.len() as f64).max(0.0),
            worst_day: (-totals[0].0).max(0.0),
            days,
            edge: totals[totals.len() - 1].0,
            shares: if sum < 0.0 {
                (0..stakes.len())
                    .map(|index| {
                        let own: f64 = totals.iter().map(|(_, day)| gain(day, index)).sum();
                        own / sum * 100.0
                    })
                    .collect()
            } else {
                Vec::new()
            },
        })
    }

    /// A thousand months if nothing is done, made of blocks of consecutive sessions, the same
    /// days for every market. The trend of the year is taken out, so that a good year promises
    /// nothing. The draw is always the same: the figures only move with the account. No stop is
    /// counted, and an account whose threshold is reached stays where it is.
    pub fn months(&self, stakes: &[Stake], capital: f64, close_out: Option<f64>) -> Option<Months> {
        let places = self.places(stakes)?;
        if stakes.is_empty() || self.days.len() < BLOCK {
            return None;
        }
        let now: f64 = stakes.iter().map(|stake| stake.margin).sum();
        let closes = |left: f64, margin: f64| {
            close_out.is_some_and(|part| margin > 0.0 && left <= margin * part / 100.0)
        };
        let mut seed: u64 = 7919;
        let mut draw = |below: usize| {
            seed = seed * 48_271 % 2_147_483_647;
            (seed as usize) % below
        };
        let (mut closing, mut empty) = (0usize, 0usize);
        // The capital of every month at each session, today first.
        let mut capitals = vec![Vec::new(); MONTH + 1];
        for _ in 0..MONTHS {
            let mut prices = vec![1.0; stakes.len()];
            let mut start = 0;
            // Every draw is made whatever happens, so that the months stay the same ones.
            let mut closed = closes(capital, now);
            let mut emptied = capital < now;
            let mut left = capital;
            capitals[0].push(capital);
            for session in 0..MONTH {
                if session % BLOCK == 0 {
                    start = draw(self.days.len() - BLOCK + 1);
                }
                if !closed {
                    let day = &self.days[start + session % BLOCK];
                    let mut margin = 0.0;
                    left = capital;
                    for (index, stake) in stakes.iter().enumerate() {
                        let place = places[index];
                        prices[index] *= 1.0 + (day[place] - self.means[place]) / 100.0;
                        left += sign(stake.side) * stake.exposure * (prices[index] - 1.0);
                        margin += stake.margin * prices[index];
                    }
                    closed = closes(left, margin);
                    emptied |= left < margin;
                }
                capitals[session + 1].push(left);
            }
            closing += usize::from(closed);
            empty += usize::from(emptied);
        }
        let share = |count: usize| count as f64 / MONTHS as f64 * 100.0;
        Some(Months {
            closing: share(closing),
            empty: share(empty),
            bands: capitals
                .into_iter()
                .map(|mut day| {
                    day.sort_by(f64::total_cmp);
                    [5, 25, 50, 75, 95].map(|part| day[MONTHS * part / 100 - 1])
                })
                .collect(),
        })
    }

    /// The chance, in percent, that the capital falls to `close_out` percent of the margin
    /// within a month if nothing is done.
    pub fn chance_of_closing(&self, stakes: &[Stake], capital: f64, close_out: f64) -> Option<f64> {
        Some(self.months(stakes, capital, Some(close_out))?.closing)
    }

    /// The pairs of positions, by their places, that gain and lose on the same days. Two
    /// positions of one market are not told: it is seen.
    pub fn same_bets(&self, stakes: &[Stake]) -> Vec<(usize, usize)> {
        let Some(places) = self.places(stakes) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for a in 0..stakes.len() {
            for b in a + 1..stakes.len() {
                let (one, other) = (places[a], places[b]);
                let spread = self.deviations[one] * self.deviations[other];
                if one == other || spread <= 0.0 {
                    continue;
                }
                let together = self
                    .days
                    .iter()
                    .map(|day| (day[one] - self.means[one]) * (day[other] - self.means[other]))
                    .sum::<f64>()
                    / self.days.len() as f64;
                let signs = sign(stakes[a].side) * sign(stakes[b].side);
                if signs * together / spread >= SAME_BET {
                    found.push((a, b));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stake(market: &str, side: Side, exposure: f64, margin: f64, loss: Option<f64>) -> Stake {
        Stake {
            market: market.into(),
            side,
            exposure,
            margin,
            stop: loss.map(|loss| Stop {
                loss,
                distance: loss / exposure * 100.0,
            }),
        }
    }

    const OPEN: Limits = Limits {
        margin: Some(50.0),
        all_stops: Some(10.0),
        one_stop: Some(3.0),
        movement: Some(10.0),
    };

    #[test]
    fn each_part_of_a_size_takes_the_rate_of_its_band() {
        let band = |min, max, rate| Band { min, max, rate };
        let bands = [band(0.0, Some(100.0), 5.0), band(100.0, None, 10.0)];
        assert_eq!(rate_of(50.0, &bands), Some(5.0));
        // 100 at 5 % and 100 at 10 %.
        assert_eq!(rate_of(200.0, &bands), Some(7.5));
        // Beyond the last band, or without one, the rate is not known.
        assert_eq!(rate_of(200.0, &bands[..1]), None);
        assert_eq!(rate_of(1.0, &[]), None);
        assert_eq!(rate_of(0.0, &bands), None);
    }

    #[test]
    fn a_stop_costs_what_is_left_to_it_and_a_passed_one_is_not_read() {
        let bought = stop_of(Side::Buy, 100.0, 98.0, 5_000.0).unwrap();
        assert!((bought.loss - 100.0).abs() < 1e-9 && (bought.distance - 2.0).abs() < 1e-9);
        let sold = stop_of(Side::Sell, 100.0, 103.0, 5_000.0).unwrap();
        assert!((sold.loss - 150.0).abs() < 1e-9);
        assert_eq!(stop_of(Side::Buy, 100.0, 101.0, 5_000.0), None);
        assert_eq!(stop_of(Side::Sell, 100.0, 99.0, 5_000.0), None);
    }

    /// The account after a move: what `breaking_move` must fall on.
    fn after(stakes: &[Stake], capital: f64, percent: f64, market: Option<&str>) -> (f64, f64) {
        let mut left = (capital, 0.0);
        for stake in stakes {
            let moved = if market.is_none_or(|market| stake.market == market) {
                percent / 100.0
            } else {
                0.0
            };
            left.0 -= stake.exposure * moved;
            let grows = if stake.side == Side::Sell { moved } else { 0.0 };
            left.1 += stake.margin * (1.0 + grows);
        }
        left
    }

    #[test]
    fn the_breaking_move_puts_the_account_exactly_at_the_threshold() {
        let stakes = [
            stake("A", Side::Buy, 15_000.0, 750.0, None),
            stake("B", Side::Sell, 11_000.0, 366.0, None),
        ];
        for market in [None, Some("A"), Some("B")] {
            let percent = breaking_move(&stakes, 2_000.0, 50.0, market).unwrap();
            let (capital, margin) = after(&stakes, 2_000.0, percent, market);
            assert!((capital - margin / 2.0).abs() < 1e-6, "{market:?}");
        }
        // Already there, never there, and nothing held.
        assert_eq!(breaking_move(&stakes, 500.0, 50.0, None), Some(0.0));
        assert_eq!(breaking_move(&stakes, 90_000.0, 50.0, None), None);
        assert_eq!(breaking_move(&[], 2_000.0, 50.0, None), None);
    }

    #[test]
    fn a_position_without_a_stop_leaves_the_losses_unsure_never_kept() {
        let stakes = [
            stake("A", Side::Buy, 10_000.0, 500.0, Some(100.0)),
            stake("B", Side::Buy, 5_000.0, 250.0, None),
        ];
        let measures = measure(&stakes, 10_000.0, Some(50.0));
        assert_eq!((measures.margin, measures.without_stop), (7.5, 1));
        assert_eq!(
            (measures.all_stops, measures.one_stop),
            (Some(1.0), Some(1.0))
        );
        assert_eq!(
            judge(&measures, &OPEN),
            [
                Standing::Kept,
                Standing::Unsure,
                Standing::Unsure,
                Standing::Kept
            ]
        );
        // Exceeded all the same when the others are enough to exceed it.
        let strict = Limits {
            all_stops: Some(0.5),
            ..OPEN
        };
        assert_eq!(judge(&measures, &strict)[1], Standing::Over);
        assert_eq!(judge(&measures, &Limits::default()), [Standing::Unset; 4]);
        // No stop at all: no figure, and still unsure.
        let none = measure(&stakes[1..], 10_000.0, None);
        assert_eq!((none.all_stops, none.movement), (None, None));
        assert_eq!(judge(&none, &OPEN)[1], Standing::Unsure);
    }

    #[test]
    fn every_way_back_leaves_no_limit_exceeded() {
        let stakes = [
            stake("A", Side::Buy, 15_000.0, 750.0, Some(240.0)),
            stake("B", Side::Sell, 11_000.0, 366.0, Some(100.0)),
            stake("C", Side::Buy, 4_600.0, 930.0, Some(20.0)),
            stake("D", Side::Buy, 4_000.0, 400.0, Some(80.0)),
        ];
        let count = |stakes: &[Stake], capital: f64| {
            judge(&measure(stakes, capital, Some(50.0)), &OPEN)
                .iter()
                .filter(|standing| **standing == Standing::Over)
                .count()
        };
        for capital in [3_500.0, 2_000.0, 1_300.0] {
            let back = way_back(&stakes, capital, Some(50.0), &OPEN).unwrap();
            let percent = back.reduce.unwrap();
            let reduced = |percent: u32| -> Vec<Stake> {
                let kept = 1.0 - f64::from(percent) / 100.0;
                stakes.iter().map(|stake| stake.resized(kept)).collect()
            };
            assert_eq!(count(&reduced(percent), capital), 0);
            assert!(count(&reduced(percent - 1), capital) > 0);
            for gone in &back.close_one {
                let mut rest = stakes.to_vec();
                rest.remove(*gone);
                assert_eq!(count(&rest, capital), 0);
            }
            if back.close_one.is_empty() && !back.close_all.is_empty() {
                let rest: Vec<Stake> = (0..stakes.len())
                    .filter(|index| !back.close_all.contains(index))
                    .map(|index| stakes[index].clone())
                    .collect();
                assert_eq!(count(&rest, capital), 0);
            }
        }
        // Within the limits: nothing to say.
        assert_eq!(way_back(&stakes, 100_000.0, Some(50.0), &OPEN), None);
    }

    fn day(index: usize) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + chrono::Days::new(index as u64)
    }

    /// Closes on the working days, from the moves given by the number of the session.
    fn closes(days: usize, moves: impl Fn(usize) -> f64) -> BTreeMap<NaiveDate, f64> {
        let mut close = 100.0;
        (0..days)
            .filter(|index| !matches!(day(*index).weekday(), Weekday::Sat | Weekday::Sun))
            .enumerate()
            .map(|(session, index)| {
                close *= 1.0 + moves(session) / 100.0;
                (day(index), close)
            })
            .collect()
    }

    fn wave(session: usize) -> f64 {
        [0.5, -1.0, 0.8, -0.4, 1.2, -2.0, 0.9][session % 7]
    }

    fn year(series: Vec<(&str, BTreeMap<NaiveDate, f64>)>) -> Option<Year> {
        let closes = series
            .into_iter()
            .map(|(market, series)| (market.to_owned(), series))
            .collect();
        year_of(&closes)
    }

    #[test]
    fn a_session_missing_from_a_market_is_left_out_for_all_and_its_move_is_not_lost() {
        let whole = closes(300, wave);
        let mut holed = whole.clone();
        let gone = *whole.keys().nth(150).unwrap();
        holed.remove(&gone);
        let found = year(vec![("A", whole.clone()), ("B", holed)]).unwrap();
        assert_eq!(found.sessions(), whole.len() - 2);
        // The move of the day after the hole spans both days, the same for the two markets.
        assert!(found
            .days
            .iter()
            .all(|moves| (moves[0] - moves[1]).abs() < 1e-9));
        // Too short, and nothing.
        assert_eq!(year(vec![("A", closes(100, wave))]), None);
        assert_eq!(year(vec![]), None);
        // Never more than a year, and no weekend.
        let mut long = closes(600, wave);
        long.insert(NaiveDate::from_ymd_opt(2027, 5, 2).unwrap(), 1.0);
        let long = year(vec![("A", long)]).unwrap();
        assert_eq!(long.sessions(), YEAR);
        assert!(long.days.iter().all(|moves| moves[0].abs() < 5.0));
    }

    #[test]
    fn the_shares_add_up_to_a_hundred_and_opposite_positions_offset() {
        let found = year(vec![
            ("A", closes(400, wave)),
            ("B", closes(400, |session| wave(session + 3))),
        ])
        .unwrap();
        let stakes = [
            stake("A", Side::Buy, 10_000.0, 500.0, None),
            stake("B", Side::Sell, 4_000.0, 200.0, None),
        ];
        let replay = found.replay(&stakes).unwrap();
        assert!((replay.shares.iter().sum::<f64>() - 100.0).abs() < 1e-6);
        assert!(replay.worst_day >= replay.bad_day && replay.bad_day > 0.0);
        // One position alone: its worst day is the worst move of its market.
        let alone = found.replay(&stakes[..1]).unwrap();
        assert!((alone.worst_day - 200.0).abs() < 1e-6);
        // The same market bought and sold: nothing is lost on any day.
        let both = [
            stake("A", Side::Buy, 10_000.0, 500.0, None),
            stake("A", Side::Sell, 10_000.0, 500.0, None),
        ];
        let flat = found.replay(&both).unwrap();
        assert!(flat.worst_day.abs() < 1e-6);
        // A market without a history gives nothing rather than something wrong.
        assert_eq!(found.replay(&[stake("Z", Side::Buy, 1.0, 1.0, None)]), None);
    }

    #[test]
    fn the_chance_is_none_when_it_cannot_happen_and_whole_when_it_must() {
        let found = year(vec![("A", closes(400, wave))]).unwrap();
        let held = [stake("A", Side::Buy, 10_000.0, 500.0, None)];
        assert_eq!(found.chance_of_closing(&held, 100_000.0, 50.0), Some(0.0));
        assert_eq!(found.chance_of_closing(&held, 250.0, 50.0), Some(100.0));
        // In between it moves with the capital, and is the same twice.
        let some = found.chance_of_closing(&held, 700.0, 50.0).unwrap();
        assert!(some > 0.0 && some < 100.0, "{some}");
        assert_eq!(found.chance_of_closing(&held, 700.0, 50.0), Some(some));
        assert!(found.chance_of_closing(&held, 900.0, 50.0).unwrap() <= some);
    }

    #[test]
    fn a_rising_year_promises_nothing() {
        // The same moves with one percent more every day: the chance does not change.
        let plain = year(vec![("A", closes(400, wave))]).unwrap();
        let rising = year(vec![("A", closes(400, |session| wave(session) + 1.0))]).unwrap();
        let held = [stake("A", Side::Buy, 10_000.0, 500.0, None)];
        assert_eq!(
            plain.chance_of_closing(&held, 700.0, 50.0),
            rising.chance_of_closing(&held, 700.0, 50.0)
        );
    }

    #[test]
    fn two_positions_that_gain_on_the_same_days_are_told() {
        let found = year(vec![
            ("A", closes(400, wave)),
            ("B", closes(400, |session| -2.0 * wave(session))),
        ])
        .unwrap();
        let bets = |a: Side, b: Side| {
            found.same_bets(&[stake("A", a, 1.0, 1.0, None), stake("B", b, 1.0, 1.0, None)])
        };
        assert_eq!(bets(Side::Buy, Side::Sell), [(0, 1)]);
        assert!(bets(Side::Buy, Side::Buy).is_empty());
        assert!(found.ordinary("A").unwrap() > 0.5);
        assert_eq!(found.ordinary("Z"), None);
    }

    #[test]
    fn the_months_spread_around_today_and_a_closed_account_stays_put() {
        let closes: BTreeMap<NaiveDate, f64> = (0..200)
            .filter_map(|day| {
                let date = NaiveDate::from_ymd_opt(2026, 1, 1)? + chrono::Days::new(day);
                Some((date, 100.0 + ((day * 37) % 11) as f64 * 0.3))
            })
            .collect();
        let year = year_of(&HashMap::from([("A".to_owned(), closes)])).unwrap();
        let stakes = [Stake {
            market: "A".into(),
            side: Side::Buy,
            exposure: 10_000.0,
            margin: 1_000.0,
            stop: None,
        }];
        let months = year.months(&stakes, 5_000.0, Some(50.0)).unwrap();
        assert_eq!((months.closing, months.bands.len()), (0.0, 21));
        assert_eq!(months.bands[0], [5_000.0; 5]);
        let last = months.bands[20];
        assert!(last.windows(2).all(|pair| pair[0] <= pair[1]) && last[0] < 5_000.0);
        // Nothing available comes before the threshold, and is likelier.
        let tight = year.months(&stakes, 1_050.0, Some(50.0)).unwrap();
        assert!(tight.empty > tight.closing);
        let closed = year.months(&stakes, 500.0, Some(50.0)).unwrap();
        assert_eq!((closed.closing, closed.bands[20]), (100.0, [500.0; 5]));
        // No threshold: none is reached.
        assert_eq!(year.months(&stakes, 500.0, None).unwrap().closing, 0.0);
        let replay = year.replay(&stakes).unwrap();
        assert_eq!(replay.days.len(), year.sessions());
        let worst = replay
            .days
            .iter()
            .filter(|day| **day <= replay.edge)
            .count();
        assert!(worst >= year.sessions().div_ceil(20));
    }
}
