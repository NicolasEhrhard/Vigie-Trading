//! Arithmetic on lines, shared by the indicators of the catalogue.
//!
//! A value is `None` while it cannot be computed; what is built on it stays `None` too.

use super::Line;

pub fn of(values: &[f64]) -> Line {
    values.iter().copied().map(Some).collect()
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

pub fn map(line: &Line, f: impl Fn(f64) -> f64) -> Line {
    line.iter().map(|value| finite(f((*value)?))).collect()
}

pub fn zip(left: &Line, right: &Line, f: impl Fn(f64, f64) -> f64) -> Line {
    left.iter()
        .zip(right)
        .map(|(left, right)| finite(f((*left)?, (*right)?)))
        .collect()
}

pub fn sub(left: &Line, right: &Line) -> Line {
    zip(left, right, |a, b| a - b)
}

pub fn add(left: &Line, right: &Line) -> Line {
    zip(left, right, |a, b| a + b)
}

/// `numerator / denominator × scale`, nothing when the denominator is zero.
pub fn ratio(numerator: &Line, denominator: &Line, scale: f64) -> Line {
    zip(numerator, denominator, |a, b| a / b * scale)
}

/// The value `by` bars earlier.
pub fn lag(line: &Line, by: usize) -> Line {
    (0..line.len())
        .map(|index| index.checked_sub(by).and_then(|from| line[from]))
        .collect()
}

/// The line drawn `by` bars later: it is then longer than the prices.
pub fn ahead(line: &Line, by: usize) -> Line {
    let mut result = vec![None; by];
    result.extend_from_slice(line);
    result
}

/// Difference with the value `by` bars earlier.
pub fn change(line: &Line, by: usize) -> Line {
    sub(line, &lag(line, by))
}

/// `f` over each window of `period` values that are all known.
pub fn window(line: &Line, period: usize, f: impl Fn(&[f64]) -> f64) -> Line {
    let mut result = vec![None; line.len()];
    if period == 0 {
        return result;
    }
    let mut values = Vec::with_capacity(period);
    for index in period - 1..line.len() {
        values.clear();
        values.extend(line[index + 1 - period..=index].iter().copied().flatten());
        if values.len() == period {
            result[index] = finite(f(&values));
        }
    }
    result
}

pub fn sum(line: &Line, period: usize) -> Line {
    window(line, period, |values| values.iter().sum())
}

pub fn sma(line: &Line, period: usize) -> Line {
    window(line, period, mean)
}

pub fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// Population standard deviation.
pub fn deviation(values: &[f64]) -> f64 {
    let middle = mean(values);
    (values.iter().map(|v| (v - middle).powi(2)).sum::<f64>() / values.len() as f64).sqrt()
}

pub fn stdev(line: &Line, period: usize) -> Line {
    window(line, period, deviation)
}

pub fn highest(line: &Line, period: usize) -> Line {
    window(line, period, |v| {
        v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    })
}

pub fn lowest(line: &Line, period: usize) -> Line {
    window(line, period, |v| {
        v.iter().copied().fold(f64::INFINITY, f64::min)
    })
}

/// Average where each new value weighs `alpha`, started with the simple average of the
/// first `period` known values. A hole gives nothing and keeps the average.
fn smoothed(line: &Line, period: usize, alpha: f64) -> Line {
    let mut result = vec![None; line.len()];
    if period == 0 {
        return result;
    }
    let mut seed = Vec::with_capacity(period);
    let mut average: Option<f64> = None;
    for (index, value) in line.iter().enumerate() {
        let Some(value) = *value else {
            if average.is_none() {
                seed.clear();
            }
            continue;
        };
        average = match average {
            Some(previous) => Some(value * alpha + previous * (1.0 - alpha)),
            None => {
                seed.push(value);
                (seed.len() == period).then(|| mean(&seed))
            }
        };
        result[index] = average;
    }
    result
}

pub fn ema(line: &Line, period: usize) -> Line {
    smoothed(line, period, 2.0 / (period as f64 + 1.0))
}

/// Wilder's smoothing.
pub fn rma(line: &Line, period: usize) -> Line {
    smoothed(line, period, 1.0 / period.max(1) as f64)
}

/// Linearly weighted average: the latest value weighs the most.
pub fn wma(line: &Line, period: usize) -> Line {
    let weights = (period * (period + 1)) as f64 / 2.0;
    window(line, period, |values| {
        values
            .iter()
            .enumerate()
            .map(|(rank, value)| value * (rank + 1) as f64)
            .sum::<f64>()
            / weights
    })
}

/// Hull's average.
pub fn hma(line: &Line, period: usize) -> Line {
    let half = wma(line, (period / 2).max(1));
    let full = wma(line, period);
    let raw = zip(&half, &full, |half, full| 2.0 * half - full);
    wma(&raw, ((period as f64).sqrt().round() as usize).max(1))
}

/// Average weighted by volume.
pub fn vwma(line: &Line, volume: &[f64], period: usize) -> Line {
    let volume = of(volume);
    ratio(
        &sum(&zip(line, &volume, |a, b| a * b), period),
        &sum(&volume, period),
        1.0,
    )
}

/// Least squares straight line over the values: (slope, value at the last one).
pub fn regression(values: &[f64]) -> (f64, f64) {
    let size = values.len() as f64;
    let middle_x = (size - 1.0) / 2.0;
    let middle_y = mean(values);
    let (mut up, mut down) = (0.0, 0.0);
    for (x, y) in values.iter().enumerate() {
        let from_x = x as f64 - middle_x;
        up += from_x * (y - middle_y);
        down += from_x * from_x;
    }
    let slope = if down == 0.0 { 0.0 } else { up / down };
    (slope, middle_y + slope * (size - 1.0 - middle_x))
}

/// Running total of the known values, from the first one.
pub fn cumulate(line: &Line) -> Line {
    let mut total = 0.0;
    line.iter()
        .map(|value| {
            total += (*value)?;
            finite(total)
        })
        .collect()
}
