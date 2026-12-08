//! The indicators of the catalogue that take more than a line of arithmetic.

use chrono::{DateTime, Datelike};
use chrono_tz::Europe::Paris;

use super::math::*;
use super::Line;

/// The candles of a chart, one list per value.
#[derive(Default)]
pub struct Bars {
    /// Start of each candle, in seconds.
    pub t: Vec<i64>,
    pub o: Vec<f64>,
    pub h: Vec<f64>,
    pub l: Vec<f64>,
    pub c: Vec<f64>,
    pub v: Vec<f64>,
}

impl Bars {
    pub(crate) fn len(&self) -> usize {
        self.c.len()
    }
    pub fn open(&self) -> Line {
        of(&self.o)
    }
    pub fn high(&self) -> Line {
        of(&self.h)
    }
    pub fn low(&self) -> Line {
        of(&self.l)
    }
    pub fn close(&self) -> Line {
        of(&self.c)
    }
    pub fn volume(&self) -> Line {
        of(&self.v)
    }
    /// (high + low) / 2
    pub fn median(&self) -> Line {
        zip(&self.high(), &self.low(), |h, l| (h + l) / 2.0)
    }
    /// (high + low + close) / 3
    pub fn typical(&self) -> Line {
        (0..self.len())
            .map(|i| Some((self.h[i] + self.l[i] + self.c[i]) / 3.0))
            .collect()
    }
    /// A value computed from this candle and the one before it.
    fn pairs(&self, f: impl Fn(usize, usize) -> f64) -> Line {
        (0..self.len())
            .map(|i| i.checked_sub(1).map(|p| f(i, p)).filter(|v| v.is_finite()))
            .collect()
    }
    /// Like `pairs`, with zero for the first candle.
    fn flows(&self, f: impl Fn(usize, usize) -> f64) -> Line {
        let mut line = self.pairs(f);
        if let Some(first) = line.first_mut() {
            *first = Some(0.0);
        }
        line
    }
    pub fn true_range(&self) -> Line {
        self.pairs(|i, p| {
            (self.h[i] - self.l[i])
                .max((self.h[i] - self.c[p]).abs())
                .max((self.l[i] - self.c[p]).abs())
        })
    }
    pub fn atr(&self, period: usize) -> Line {
        rma(&self.true_range(), period)
    }
    /// Usual distance between two candles, in seconds.
    fn spacing(&self) -> i64 {
        let mut gaps: Vec<i64> = self.t.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_unstable();
        gaps.get(gaps.len() / 2).copied().unwrap_or(86_400)
    }
    /// The period VWAP and pivots start over with: the day under a day, the month for daily
    /// candles, the year above. In Paris time.
    fn anchors(&self) -> Vec<(i32, u32)> {
        let spacing = self.spacing();
        self.t
            .iter()
            .map(|&t| {
                let day = DateTime::from_timestamp(t, 0)
                    .unwrap_or_default()
                    .with_timezone(&Paris)
                    .date_naive();
                if spacing < 80_000 {
                    (day.year(), day.ordinal())
                } else if spacing < 6 * 86_400 {
                    (day.year(), day.month())
                } else {
                    (day.year(), 0)
                }
            })
            .collect()
    }
}

fn percent_change(line: &Line, by: usize) -> Line {
    zip(line, &lag(line, by), |now, then| (now / then - 1.0) * 100.0)
}

pub fn roc(bars: &Bars, period: usize) -> Line {
    percent_change(&bars.close(), period)
}

fn rsi_of(line: &Line, period: usize) -> Line {
    let moved = change(line, 1);
    let gains = rma(&map(&moved, |v| v.max(0.0)), period);
    let losses = rma(&map(&moved, |v| (-v).max(0.0)), period);
    zip(&gains, &losses, |gain, loss| {
        if loss == 0.0 {
            100.0
        } else {
            100.0 - 100.0 / (1.0 + gain / loss)
        }
    })
}

/// Position of `value` between the lowest low and the highest high, from 0 to 100.
fn position(value: &Line, high: &Line, low: &Line, period: usize) -> Line {
    let top = highest(high, period);
    let bottom = lowest(low, period);
    (0..value.len())
        .map(|i| {
            let (value, top, bottom) = (value[i]?, top[i]?, bottom[i]?);
            Some(if top == bottom {
                50.0
            } else {
                (value - bottom) / (top - bottom) * 100.0
            })
        })
        .collect()
}

pub fn stochastic_rsi(bars: &Bars, rsi: usize, stoch: usize, k: usize, d: usize) -> Vec<Line> {
    let base = rsi_of(&bars.close(), rsi);
    let k = sma(&position(&base, &base, &base, stoch), k);
    let d = sma(&k, d);
    vec![k, d]
}

pub fn connors_rsi(bars: &Bars, rsi: usize, streak: usize, rank: usize) -> Line {
    let mut run = 0.0_f64;
    let runs: Line = (0..bars.len())
        .map(|i| {
            if i > 0 {
                run = match bars.c[i].total_cmp(&bars.c[i - 1]) {
                    std::cmp::Ordering::Greater => run.max(0.0) + 1.0,
                    std::cmp::Ordering::Less => run.min(0.0) - 1.0,
                    std::cmp::Ordering::Equal => 0.0,
                };
            }
            Some(run)
        })
        .collect();
    // Share of the earlier moves that were smaller than today's.
    let moves = roc(bars, 1);
    let ranked = window(&moves, rank + 1, |values| {
        let (last, before) = values.split_last().expect("a window is not empty");
        before.iter().filter(|v| *v < last).count() as f64 / before.len() as f64 * 100.0
    });
    let sum = add(&rsi_of(&bars.close(), rsi), &rsi_of(&runs, streak));
    zip(&sum, &ranked, |a, b| (a + b) / 3.0)
}

pub fn cci(bars: &Bars, period: usize) -> Line {
    window(&bars.typical(), period, |values| {
        let middle = mean(values);
        let spread = values.iter().map(|v| (v - middle).abs()).sum::<f64>() / values.len() as f64;
        (values[values.len() - 1] - middle) / (0.015 * spread)
    })
}

pub fn chande_momentum(bars: &Bars, period: usize) -> Line {
    let moved = change(&bars.close(), 1);
    let up = sum(&map(&moved, |v| v.max(0.0)), period);
    let down = sum(&map(&moved, |v| (-v).max(0.0)), period);
    zip(&up, &down, |up, down| (up - down) / (up + down) * 100.0)
}

pub fn choppiness(bars: &Bars, period: usize) -> Line {
    let travelled = sum(&bars.true_range(), period);
    let top = highest(&bars.high(), period);
    let bottom = lowest(&bars.low(), period);
    ratio(&travelled, &sub(&top, &bottom), 1.0)
        .iter()
        .map(|v| Some((*v)?.log10() / (period as f64).log10() * 100.0))
        .collect()
}

/// Angle of the 34 average, in degrees: near zero, the price goes sideways.
pub fn chop_zone(bars: &Bars) -> Line {
    let average = ema(&bars.close(), 34);
    let before = lag(&average, 1);
    let top = highest(&bars.high(), 30);
    let bottom = lowest(&bars.low(), 30);
    let typical = bars.typical();
    (0..bars.len())
        .map(|i| {
            let span = 25.0 / (top[i]? - bottom[i]?) * bottom[i]?;
            let rise = (before[i]? - average[i]?) / typical[i]? * span;
            let angle = (1.0 / (1.0 + rise * rise).sqrt())
                .acos()
                .to_degrees()
                .round();
            Some(if rise > 0.0 { -angle } else { angle }).filter(|v| v.is_finite())
        })
        .collect()
}

pub fn detrended(bars: &Bars, period: usize) -> Line {
    let back = lag(&sma(&bars.close(), period), period / 2 + 1);
    sub(&bars.close(), &back)
}

/// +DI, −DI and the average directional index.
pub fn directional(bars: &Bars, period: usize, smoothing: usize) -> [Line; 3] {
    let up = bars.pairs(|i, p| {
        let (up, down) = (bars.h[i] - bars.h[p], bars.l[p] - bars.l[i]);
        if up > down && up > 0.0 {
            up
        } else {
            0.0
        }
    });
    let down = bars.pairs(|i, p| {
        let (up, down) = (bars.h[i] - bars.h[p], bars.l[p] - bars.l[i]);
        if down > up && down > 0.0 {
            down
        } else {
            0.0
        }
    });
    let range = bars.atr(period);
    let plus = ratio(&rma(&up, period), &range, 100.0);
    let minus = ratio(&rma(&down, period), &range, 100.0);
    let index = zip(&plus, &minus, |p, m| {
        if p + m == 0.0 {
            0.0
        } else {
            (p - m).abs() / (p + m) * 100.0
        }
    });
    let average = rma(&index, smoothing);
    [plus, minus, average]
}

/// How recently the highest high and the lowest low were made, from 0 to 100.
pub fn aroon(bars: &Bars, period: usize) -> [Line; 2] {
    let since = |values: &[f64], best: fn(f64, f64) -> bool| {
        let mut at = 0;
        for (index, value) in values.iter().enumerate() {
            if best(*value, values[at]) {
                at = index;
            }
        }
        at as f64 / (values.len() - 1) as f64 * 100.0
    };
    [
        window(&bars.high(), period + 1, |v| since(v, |a, b| a >= b)),
        window(&bars.low(), period + 1, |v| since(v, |a, b| a <= b)),
    ]
}

pub fn awesome(bars: &Bars) -> Line {
    let middle = bars.median();
    sub(&sma(&middle, 5), &sma(&middle, 34))
}

pub fn balance_of_power(bars: &Bars) -> Line {
    (0..bars.len())
        .map(|i| {
            let range = bars.h[i] - bars.l[i];
            Some(if range == 0.0 {
                0.0
            } else {
                (bars.c[i] - bars.o[i]) / range
            })
        })
        .collect()
}

/// Fisher transform and its trigger (the value before).
pub fn fisher(bars: &Bars, period: usize) -> Vec<Line> {
    let middle = bars.median();
    let place = position(&middle, &middle, &middle, period);
    let (mut value, mut result) = (0.0_f64, 0.0_f64);
    let line: Line = place
        .iter()
        .map(|place| {
            let place = (*place)? / 100.0;
            value = (0.66 * (place - 0.5) + 0.67 * value).clamp(-0.999, 0.999);
            result = 0.5 * ((1.0 + value) / (1.0 - value)).ln() + 0.5 * result;
            Some(result)
        })
        .collect();
    let trigger = lag(&line, 1);
    vec![line, trigger]
}

pub fn know_sure_thing(bars: &Bars, signal: usize) -> Vec<Line> {
    let part =
        |period, average, weight: f64| map(&sma(&roc(bars, period), average), |v| v * weight);
    let line = add(
        &add(&part(10, 10, 1.0), &part(15, 10, 2.0)),
        &add(&part(20, 10, 3.0), &part(30, 15, 4.0)),
    );
    let signal = sma(&line, signal);
    vec![line, signal]
}

/// Oscillator between two exponential averages, in percent, with its signal and the gap.
pub fn price_oscillator(line: &Line, fast: usize, slow: usize, signal: usize) -> Vec<Line> {
    let slow = ema(line, slow);
    let value = ratio(&sub(&ema(line, fast), &slow), &slow, 100.0);
    let signal = ema(&value, signal);
    let gap = sub(&value, &signal);
    vec![value, signal, gap]
}

/// Weights 1, 2, 2, 1 over the last four values.
fn symmetric(line: &Line) -> Line {
    window(line, 4, |v| (v[0] + 2.0 * v[1] + 2.0 * v[2] + v[3]) / 6.0)
}

pub fn relative_vigor(bars: &Bars, period: usize) -> Vec<Line> {
    let body = symmetric(&sub(&bars.close(), &bars.open()));
    let range = symmetric(&sub(&bars.high(), &bars.low()));
    let value = ratio(&sum(&body, period), &sum(&range, period), 1.0);
    let signal = symmetric(&value);
    vec![value, signal]
}

pub fn relative_volatility(bars: &Bars, period: usize, smoothing: usize) -> Line {
    let spread = stdev(&bars.close(), period);
    let moved = change(&bars.close(), 1);
    let up = ema(
        &zip(&spread, &moved, |s, m| if m <= 0.0 { 0.0 } else { s }),
        smoothing,
    );
    let down = ema(
        &zip(&spread, &moved, |s, m| if m > 0.0 { 0.0 } else { s }),
        smoothing,
    );
    zip(&up, &down, |up, down| up / (up + down) * 100.0)
}

/// Doubly smoothed momentum divided by its doubly smoothed size, between −1 and 1.
pub fn true_strength(bars: &Bars, long: usize, short: usize) -> Line {
    let moved = change(&bars.close(), 1);
    let twice = |line: &Line| ema(&ema(line, long), short);
    ratio(&twice(&moved), &twice(&map(&moved, f64::abs)), 1.0)
}

pub fn stochastic_momentum(bars: &Bars, period: usize, smoothing: usize) -> Vec<Line> {
    let top = highest(&bars.high(), period);
    let bottom = lowest(&bars.low(), period);
    let middle = zip(&top, &bottom, |t, b| (t + b) / 2.0);
    let twice = |line: &Line| ema(&ema(line, smoothing), smoothing);
    let value = ratio(
        &twice(&sub(&bars.close(), &middle)),
        &twice(&sub(&top, &bottom)),
        200.0,
    );
    let signal = ema(&value, smoothing);
    vec![value, signal]
}

pub fn trix(bars: &Bars, period: usize) -> Line {
    let smoothed = ema(
        &ema(&ema(&map(&bars.close(), f64::ln), period), period),
        period,
    );
    map(&change(&smoothed, 1), |v| v * 10_000.0)
}

pub fn ultimate(bars: &Bars, short: usize, middle: usize, long: usize) -> Line {
    let bought = bars.pairs(|i, p| bars.c[i] - bars.l[i].min(bars.c[p]));
    let range = bars.pairs(|i, p| bars.h[i].max(bars.c[p]) - bars.l[i].min(bars.c[p]));
    let average = |period| ratio(&sum(&bought, period), &sum(&range, period), 1.0);
    let first = zip(&average(short), &average(middle), |a, b| 4.0 * a + 2.0 * b);
    zip(&first, &average(long), |sum, c| (sum + c) / 7.0 * 100.0)
}

pub fn williams_r(bars: &Bars, period: usize) -> Line {
    map(
        &position(&bars.close(), &bars.high(), &bars.low(), period),
        |v| v - 100.0,
    )
}

/// Correlation of the closes with time, between −1 (falling) and 1 (rising).
pub fn trend_strength(bars: &Bars, period: usize) -> Line {
    window(&bars.close(), period, |values| {
        let (slope, _) = regression(values);
        let size = values.len() as f64;
        let time = ((size * size - 1.0) / 12.0).sqrt();
        let spread = deviation(values);
        if spread == 0.0 {
            0.0
        } else {
            slope * time / spread
        }
    })
}

pub fn vortex(bars: &Bars, period: usize) -> Vec<Line> {
    let travelled = sum(&bars.true_range(), period);
    let up = bars.pairs(|i, p| (bars.h[i] - bars.l[p]).abs());
    let down = bars.pairs(|i, p| (bars.l[i] - bars.h[p]).abs());
    vec![
        ratio(&sum(&up, period), &travelled, 1.0),
        ratio(&sum(&down, period), &travelled, 1.0),
    ]
}

pub fn ulcer(bars: &Bars, period: usize) -> Line {
    let top = highest(&bars.close(), period);
    let fall = zip(&bars.close(), &top, |c, t| ((c / t - 1.0) * 100.0).powi(2));
    map(&sma(&fall, period), f64::sqrt)
}

/// Rising candles for one falling candle.
pub fn advance_decline(bars: &Bars, period: usize) -> Line {
    let count = |rising: bool| -> Line {
        (0..bars.len())
            .map(|i| {
                let found = if rising {
                    bars.c[i] > bars.o[i]
                } else {
                    bars.c[i] < bars.o[i]
                };
                Some(f64::from(u8::from(found)))
            })
            .collect()
    };
    ratio(&sum(&count(true), period), &sum(&count(false), period), 1.0)
}

/// Share of the last closes that rose, in percent.
pub fn majority_rule(bars: &Bars, period: usize) -> Line {
    let rose = bars.pairs(|i, p| f64::from(u8::from(bars.c[i] > bars.c[p])));
    map(&sma(&rose, period), |v| v * 100.0)
}

/// Wilder's swing index, accumulated. `limit` is the largest move of a session.
pub fn accumulative_swing(bars: &Bars, limit: f64) -> Line {
    let swing = bars.flows(|i, p| {
        let above = (bars.h[i] - bars.c[p]).abs();
        let below = (bars.l[i] - bars.c[p]).abs();
        let height = bars.h[i] - bars.l[i];
        let body = (bars.c[p] - bars.o[p]).abs();
        let range = if above >= below && above >= height {
            above - 0.5 * below + 0.25 * body
        } else if below >= above && below >= height {
            below - 0.5 * above + 0.25 * body
        } else {
            height + 0.25 * body
        };
        if range == 0.0 {
            return 0.0;
        }
        let moved =
            bars.c[i] - bars.c[p] + 0.5 * (bars.c[i] - bars.o[i]) + 0.25 * (bars.c[p] - bars.o[p]);
        50.0 * moved / range * above.max(below) / limit
    });
    cumulate(&swing)
}

pub fn mass_index(bars: &Bars, period: usize) -> Line {
    let range = sub(&bars.high(), &bars.low());
    let once = ema(&range, 9);
    sum(&ratio(&once, &ema(&once, 9), 1.0), period)
}

// Volume

/// Where the close sits in the candle, from −1 to 1, times the volume.
fn money_flow(bars: &Bars) -> Line {
    (0..bars.len())
        .map(|i| {
            let range = bars.h[i] - bars.l[i];
            Some(if range == 0.0 {
                0.0
            } else {
                ((bars.c[i] - bars.l[i]) - (bars.h[i] - bars.c[i])) / range * bars.v[i]
            })
        })
        .collect()
}

pub fn accumulation(bars: &Bars) -> Line {
    cumulate(&money_flow(bars))
}

pub fn chaikin_money_flow(bars: &Bars, period: usize) -> Line {
    ratio(
        &sum(&money_flow(bars), period),
        &sum(&bars.volume(), period),
        1.0,
    )
}

pub fn chaikin_oscillator(bars: &Bars, fast: usize, slow: usize) -> Line {
    let line = accumulation(bars);
    sub(&ema(&line, fast), &ema(&line, slow))
}

pub fn ease_of_movement(bars: &Bars, period: usize) -> Line {
    let ease = bars.pairs(|i, p| {
        if bars.v[i] == 0.0 {
            return 0.0;
        }
        let moved = (bars.h[i] + bars.l[i] - bars.h[p] - bars.l[p]) / 2.0;
        10_000.0 * moved * (bars.h[i] - bars.l[i]) / bars.v[i]
    });
    sma(&ease, period)
}

pub fn force_index(bars: &Bars, period: usize) -> Line {
    ema(
        &bars.pairs(|i, p| (bars.c[i] - bars.c[p]) * bars.v[i]),
        period,
    )
}

pub fn klinger(bars: &Bars) -> Vec<Line> {
    let price = |i: usize| bars.h[i] + bars.l[i] + bars.c[i];
    let signed = bars.pairs(|i, p| {
        if price(i) >= price(p) {
            bars.v[i]
        } else {
            -bars.v[i]
        }
    });
    let value = sub(&ema(&signed, 34), &ema(&signed, 55));
    let signal = ema(&value, 13);
    vec![value, signal]
}

pub fn money_flow_index(bars: &Bars, period: usize) -> Line {
    let price = bars.typical();
    let flow = |rising: bool| {
        bars.pairs(|i, p| {
            let (now, before) = (price[i].unwrap_or_default(), price[p].unwrap_or_default());
            let kept = if rising { now > before } else { now < before };
            if kept {
                now * bars.v[i]
            } else {
                0.0
            }
        })
    };
    zip(
        &sum(&flow(true), period),
        &sum(&flow(false), period),
        |up, down| {
            if down == 0.0 {
                100.0
            } else {
                100.0 - 100.0 / (1.0 + up / down)
            }
        },
    )
}

pub fn net_volume(bars: &Bars) -> Line {
    bars.flows(|i, p| match bars.c[i].total_cmp(&bars.c[p]) {
        std::cmp::Ordering::Greater => bars.v[i],
        std::cmp::Ordering::Less => -bars.v[i],
        std::cmp::Ordering::Equal => 0.0,
    })
}

pub fn on_balance_volume(bars: &Bars) -> Line {
    cumulate(&net_volume(bars))
}

pub fn price_volume_trend(bars: &Bars) -> Line {
    cumulate(&bars.flows(|i, p| (bars.c[i] / bars.c[p] - 1.0) * bars.v[i]))
}

/// Negative (`quiet`) or positive volume index: follows the price only on the days when the
/// volume falls, or rises.
pub fn volume_index(bars: &Bars, quiet: bool, signal: usize) -> Vec<Line> {
    let mut value = 1000.0;
    let line: Line = (0..bars.len())
        .map(|i| {
            if i > 0 {
                let counts = if quiet {
                    bars.v[i] < bars.v[i - 1]
                } else {
                    bars.v[i] > bars.v[i - 1]
                };
                if counts && bars.c[i - 1] != 0.0 {
                    value *= bars.c[i] / bars.c[i - 1];
                }
            }
            Some(value)
        })
        .collect();
    let signal = ema(&line, signal);
    vec![line, signal]
}

// Over the prices

pub fn double_ema(line: &Line, period: usize) -> Line {
    let once = ema(line, period);
    zip(&once, &ema(&once, period), |a, b| 2.0 * a - b)
}

pub fn triple_ema(line: &Line, period: usize) -> Line {
    let once = ema(line, period);
    let twice = ema(&once, period);
    let thrice = ema(&twice, period);
    add(&zip(&once, &twice, |a, b| 3.0 * (a - b)), &thrice)
}

pub fn least_squares(line: &Line, period: usize) -> Line {
    window(line, period, |values| regression(values).1)
}

pub fn arnaud_legoux(bars: &Bars, period: usize, offset: f64, sigma: f64) -> Line {
    let middle = offset * (period - 1) as f64;
    let width = period as f64 / sigma;
    let weights: Vec<f64> = (0..period)
        .map(|i| (-(i as f64 - middle).powi(2) / (2.0 * width * width)).exp())
        .collect();
    let total: f64 = weights.iter().sum();
    window(&bars.close(), period, |values| {
        values.iter().zip(&weights).map(|(v, w)| v * w).sum::<f64>() / total
    })
}

/// Kaufman's average: quick when the price trends, slow when it hesitates.
pub fn kaufman(bars: &Bars, period: usize) -> Line {
    let close = bars.close();
    let direct = map(&change(&close, period), f64::abs);
    let travelled = sum(&map(&change(&close, 1), f64::abs), period);
    let (quick, slow) = (2.0 / 3.0, 2.0 / 31.0);
    let mut value: Option<f64> = None;
    (0..bars.len())
        .map(|i| {
            let (direct, travelled) = (direct[i]?, travelled[i]?);
            let efficiency = if travelled == 0.0 {
                0.0
            } else {
                direct / travelled
            };
            let speed = (efficiency * (quick - slow) + slow).powi(2);
            let previous = value.unwrap_or(bars.c[i - 1]);
            value = Some(previous + speed * (bars.c[i] - previous));
            value
        })
        .collect()
}

pub fn mcginley(bars: &Bars, period: usize) -> Line {
    let start = ema(&bars.close(), period);
    let mut value: Option<f64> = None;
    (0..bars.len())
        .map(|i| {
            value = match value {
                Some(previous) => {
                    let pace = period as f64 * (bars.c[i] / previous).powi(4);
                    Some(previous + (bars.c[i] - previous) / pace)
                }
                None => start[i],
            };
            value.filter(|v| v.is_finite())
        })
        .collect()
}

/// Square root of the mean squared distance to the regression line.
fn standard_error_of(values: &[f64]) -> f64 {
    let (slope, last) = regression(values);
    let size = values.len();
    let total: f64 = values
        .iter()
        .enumerate()
        .map(|(x, y)| (y - (last - slope * (size - 1 - x) as f64)).powi(2))
        .sum();
    (total / (size.saturating_sub(2)).max(1) as f64).sqrt()
}

pub fn standard_error(bars: &Bars, period: usize) -> Line {
    window(&bars.close(), period, standard_error_of)
}

pub fn standard_error_bands(bars: &Bars, period: usize, width: f64, smoothing: usize) -> Vec<Line> {
    let middle = sma(&least_squares(&bars.close(), period), smoothing);
    let spread = sma(&standard_error(bars, period), smoothing);
    vec![
        zip(&middle, &spread, |m, s| m + width * s),
        middle.clone(),
        zip(&middle, &spread, |m, s| m - width * s),
    ]
}

/// A straight line through the last `period` closes, and `width` deviations around it.
pub fn regression_channel(bars: &Bars, period: usize, width: f64) -> Vec<Line> {
    let size = bars.len().min(period);
    let mut lines = vec![vec![None; bars.len()]; 3];
    if size < 2 {
        return lines;
    }
    let values = &bars.c[bars.len() - size..];
    let (slope, last) = regression(values);
    let at = |x: usize| last - slope * (size - 1 - x) as f64;
    let spread = (values
        .iter()
        .enumerate()
        .map(|(x, y)| (y - at(x)).powi(2))
        .sum::<f64>()
        / size as f64)
        .sqrt();
    for x in 0..size {
        let index = bars.len() - size + x;
        lines[0][index] = Some(at(x) + width * spread);
        lines[1][index] = Some(at(x));
        lines[2][index] = Some(at(x) - width * spread);
    }
    lines
}

/// Tenkan, Kijun, Chikou (the close, `shift` bars back) and the two sides of the cloud,
/// drawn `shift` bars ahead.
pub fn ichimoku(bars: &Bars, tenkan: usize, kijun: usize, span: usize, shift: usize) -> Vec<Line> {
    let middle = |period| {
        zip(
            &highest(&bars.high(), period),
            &lowest(&bars.low(), period),
            |h, l| (h + l) / 2.0,
        )
    };
    let by = shift.saturating_sub(1);
    let (fast, slow) = (middle(tenkan), middle(kijun));
    let behind: Line = (0..bars.len())
        .map(|i| bars.c.get(i + by).copied())
        .collect();
    let first = ahead(&zip(&fast, &slow, |a, b| (a + b) / 2.0), by);
    let second = ahead(&middle(span), by);
    vec![fast, slow, behind, first, second]
}

/// Jaw, teeth and lips: smoothed averages of the median price, each drawn ahead.
pub fn alligator(bars: &Bars) -> Vec<Line> {
    let middle = bars.median();
    vec![
        ahead(&rma(&middle, 13), 8),
        ahead(&rma(&middle, 8), 5),
        ahead(&rma(&middle, 5), 3),
    ]
}

pub fn gator(bars: &Bars) -> Vec<Line> {
    let mut lines = alligator(bars);
    lines.iter_mut().for_each(|line| line.truncate(bars.len()));
    vec![
        zip(&lines[0], &lines[1], |jaw, teeth| (jaw - teeth).abs()),
        zip(&lines[1], &lines[2], |teeth, lips| -(teeth - lips).abs()),
    ]
}

/// A high (or a low) beyond the two candles on each side.
pub fn fractals(bars: &Bars) -> Vec<Line> {
    let mut up = vec![None; bars.len()];
    let mut down = vec![None; bars.len()];
    for i in 2..bars.len().saturating_sub(2) {
        let around = [i - 2, i - 1, i + 1, i + 2];
        if around.iter().all(|&other| bars.h[other] < bars.h[i]) {
            up[i] = Some(bars.h[i]);
        }
        if around.iter().all(|&other| bars.l[other] > bars.l[i]) {
            down[i] = Some(bars.l[i]);
        }
    }
    vec![up, down]
}

/// Wilder's stop and reverse.
pub fn parabolic_sar(bars: &Bars, start: f64, step: f64, most: f64) -> Line {
    let mut result = vec![None; bars.len()];
    if bars.len() < 2 {
        return result;
    }
    let mut rising = bars.c[1] >= bars.c[0];
    let mut stop = if rising { bars.l[0] } else { bars.h[0] };
    let mut extreme = if rising { bars.h[0] } else { bars.l[0] };
    let mut speed = start;
    for i in 1..bars.len() {
        stop += speed * (extreme - stop);
        // The stop never enters the two candles before.
        let before = i.saturating_sub(2)..i;
        stop = if rising {
            bars.l[before].iter().copied().fold(stop, f64::min)
        } else {
            bars.h[before].iter().copied().fold(stop, f64::max)
        };
        let broken = if rising {
            bars.l[i] < stop
        } else {
            bars.h[i] > stop
        };
        if broken {
            rising = !rising;
            stop = extreme;
            extreme = if rising { bars.h[i] } else { bars.l[i] };
            speed = start;
        } else {
            let further = if rising {
                bars.h[i] > extreme
            } else {
                bars.l[i] < extreme
            };
            if further {
                extreme = if rising { bars.h[i] } else { bars.l[i] };
                speed = (speed + step).min(most);
            }
        }
        result[i] = Some(stop);
    }
    result
}

/// Support under a rising price, resistance over a falling one.
pub fn supertrend(bars: &Bars, period: usize, factor: f64) -> Vec<Line> {
    let range = bars.atr(period);
    let mut up = vec![None; bars.len()];
    let mut down = vec![None; bars.len()];
    // (lower band, upper band, rising)
    let mut previous: Option<(f64, f64, bool)> = None;
    for i in 0..bars.len() {
        let Some(range) = range[i] else { continue };
        let middle = (bars.h[i] + bars.l[i]) / 2.0;
        let (mut low, mut high) = (middle - factor * range, middle + factor * range);
        let mut rising = false;
        if let Some((last_low, last_high, was_rising)) = previous {
            if bars.c[i - 1] > last_low {
                low = low.max(last_low);
            }
            if bars.c[i - 1] < last_high {
                high = high.min(last_high);
            }
            rising = if was_rising {
                bars.c[i] >= low
            } else {
                bars.c[i] > high
            };
        }
        if rising {
            up[i] = Some(low);
        } else {
            down[i] = Some(high);
        }
        previous = Some((low, high, rising));
    }
    vec![up, down]
}

/// Trailing stop at a distance of `factor` average true ranges.
pub fn volatility_stop(bars: &Bars, period: usize, factor: f64) -> Vec<Line> {
    let range = bars.atr(period);
    let mut up = vec![None; bars.len()];
    let mut down = vec![None; bars.len()];
    let mut state: Option<(f64, f64, f64, bool)> = None;
    for i in 0..bars.len() {
        let Some(range) = range[i] else { continue };
        let (price, distance) = (bars.c[i], factor * range);
        let (mut top, mut bottom, mut stop, mut rising) =
            state.unwrap_or((price, price, price - distance, true));
        top = top.max(price);
        bottom = bottom.min(price);
        stop = if rising {
            stop.max(top - distance)
        } else {
            stop.min(bottom + distance)
        };
        if (price >= stop) != rising {
            rising = !rising;
            (top, bottom) = (price, price);
            stop = if rising {
                price - distance
            } else {
                price + distance
            };
        }
        if rising {
            up[i] = Some(stop);
        } else {
            down[i] = Some(stop);
        }
        state = Some((top, bottom, stop, rising));
    }
    vec![up, down]
}

pub fn chande_kroll(bars: &Bars, period: usize, factor: f64, smoothing: usize) -> Vec<Line> {
    let range = bars.atr(period);
    let high = zip(&highest(&bars.high(), period), &range, |h, r| {
        h - factor * r
    });
    let low = zip(&lowest(&bars.low(), period), &range, |l, r| l + factor * r);
    vec![highest(&high, smoothing), lowest(&low, smoothing)]
}

pub fn chandelier(bars: &Bars, period: usize, factor: f64) -> Vec<Line> {
    let range = bars.atr(period);
    vec![
        zip(&highest(&bars.high(), period), &range, |h, r| {
            h - factor * r
        }),
        zip(&lowest(&bars.low(), period), &range, |l, r| l + factor * r),
    ]
}

/// Volume weighted average price, started over at each period.
pub fn vwap(bars: &Bars) -> Line {
    let anchors = bars.anchors();
    let price = bars.typical();
    let (mut paid, mut volume) = (0.0, 0.0);
    (0..bars.len())
        .map(|i| {
            if i > 0 && anchors[i] != anchors[i - 1] {
                (paid, volume) = (0.0, 0.0);
            }
            paid += price[i]? * bars.v[i];
            volume += bars.v[i];
            (volume > 0.0).then(|| paid / volume)
        })
        .collect()
}

/// P, R1, S1, R2, S2, R3, S3 from the high, low and close of the period before.
pub fn pivots(bars: &Bars) -> Vec<Line> {
    let anchors = bars.anchors();
    let mut lines = vec![vec![None; bars.len()]; 7];
    let mut levels: Option<[f64; 7]> = None;
    let (mut high, mut low) = (f64::NEG_INFINITY, f64::INFINITY);
    for i in 0..bars.len() {
        if i > 0 && anchors[i] != anchors[i - 1] {
            let close = bars.c[i - 1];
            let p = (high + low + close) / 3.0;
            levels = Some([
                p,
                2.0 * p - low,
                2.0 * p - high,
                p + (high - low),
                p - (high - low),
                high + 2.0 * (p - low),
                low - 2.0 * (high - p),
            ]);
            (high, low) = (f64::NEG_INFINITY, f64::INFINITY);
        }
        high = high.max(bars.h[i]);
        low = low.min(bars.l[i]);
        if let Some(levels) = levels {
            for (line, level) in lines.iter_mut().zip(levels) {
                line[i] = Some(level);
            }
        }
    }
    lines
}

/// Highest high and lowest low of the 52 weeks up to each candle.
pub fn year_range(bars: &Bars) -> Vec<Line> {
    const YEAR: i64 = 364 * 86_400;
    let extreme = |values: &[f64], better: fn(f64, f64) -> bool| -> Line {
        // Candidates in order of time, each better than those after it.
        let mut kept = std::collections::VecDeque::<usize>::new();
        (0..values.len())
            .map(|i| {
                while kept.back().is_some_and(|&b| !better(values[b], values[i])) {
                    kept.pop_back();
                }
                kept.push_back(i);
                while kept.front().is_some_and(|&f| bars.t[i] - bars.t[f] > YEAR) {
                    kept.pop_front();
                }
                kept.front().map(|&f| values[f])
            })
            .collect()
    };
    vec![
        extreme(&bars.h, |a, b| a > b),
        extreme(&bars.l, |a, b| a < b),
    ]
}

/// The turning points reached by moves of at least `percent`; a line joins them.
pub fn zig_zag(bars: &Bars, percent: f64) -> Line {
    let mut result = vec![None; bars.len()];
    if bars.len() < 2 {
        return result;
    }
    let share = percent / 100.0;
    // The extreme of the move under way, and its direction once known.
    let (mut high, mut low) = (0, 0);
    let mut rising: Option<bool> = None;
    for i in 1..bars.len() {
        if bars.h[i] > bars.h[high] && rising != Some(false) {
            high = i;
        }
        if bars.l[i] < bars.l[low] && rising != Some(true) {
            low = i;
        }
        let fell = bars.l[i] <= bars.h[high] * (1.0 - share) && i > high;
        let rose = bars.h[i] >= bars.l[low] * (1.0 + share) && i > low;
        match rising {
            Some(true) if fell => {
                result[high] = Some(bars.h[high]);
                (rising, low) = (Some(false), i);
            }
            Some(false) if rose => {
                result[low] = Some(bars.l[low]);
                (rising, high) = (Some(true), i);
            }
            None if rose && (!fell || low < high) => {
                result[low] = Some(bars.l[low]);
                (rising, high) = (Some(true), i);
            }
            None if fell => {
                result[high] = Some(bars.h[high]);
                (rising, low) = (Some(false), i);
            }
            _ => {}
        }
    }
    // The end of the move under way.
    match rising {
        Some(true) => result[high] = Some(bars.h[high]),
        Some(false) => result[low] = Some(bars.l[low]),
        None => {}
    }
    result
}

/// Annualised standard deviation of the returns, in percent.
pub fn historical_volatility(bars: &Bars, period: usize) -> Line {
    let spacing = bars.spacing();
    let per_year: f64 = if spacing > 20 * 86_400 {
        12.0
    } else if spacing > 5 * 86_400 {
        52.0
    } else {
        365.0
    };
    let returns = bars.pairs(|i, p| (bars.c[i] / bars.c[p]).ln());
    map(&stdev(&returns, period), |v| v * per_year.sqrt() * 100.0)
}
