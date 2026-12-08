//! Technical indicators on closing prices (§ 6.6).
//!
//! Every result has the length of its input, with `None` while it cannot be computed.

pub mod catalog;
mod math;
pub mod studies;

pub type Line = Vec<Option<f64>>;

#[derive(Debug)]
pub struct Bollinger {
    pub upper: Line,
    pub middle: Line,
    pub lower: Line,
}

#[derive(Debug)]
pub struct Macd {
    pub macd: Line,
    pub signal: Line,
    pub histogram: Line,
}

#[derive(Debug)]
pub struct Stochastic {
    pub k: Line,
    pub d: Line,
}

/// Simple moving average.
pub fn sma(closes: &[f64], period: usize) -> Line {
    let mut result = vec![None; closes.len()];
    if period == 0 {
        return result;
    }
    for (offset, window) in closes.windows(period).enumerate() {
        result[offset + period - 1] = Some(window.iter().sum::<f64>() / period as f64);
    }
    result
}

/// Exponential moving average, started with the simple one.
pub fn ema(closes: &[f64], period: usize) -> Line {
    let mut result = vec![None; closes.len()];
    if period == 0 || closes.len() < period {
        return result;
    }
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut value = closes[..period].iter().sum::<f64>() / period as f64;
    result[period - 1] = Some(value);
    for index in period..closes.len() {
        value = closes[index] * alpha + value * (1.0 - alpha);
        result[index] = Some(value);
    }
    result
}

/// Bollinger bands with the population standard deviation.
pub fn bollinger(closes: &[f64], period: usize, width: f64) -> Bollinger {
    let middle = sma(closes, period);
    let mut upper = vec![None; closes.len()];
    let mut lower = vec![None; closes.len()];
    for (index, mean) in middle.iter().enumerate() {
        let Some(mean) = *mean else { continue };
        let variance = closes[index + 1 - period..=index]
            .iter()
            .map(|close| (close - mean).powi(2))
            .sum::<f64>()
            / period as f64;
        upper[index] = Some(mean + width * variance.sqrt());
        lower[index] = Some(mean - width * variance.sqrt());
    }
    Bollinger {
        upper,
        middle,
        lower,
    }
}

/// Relative strength index, smoothed as Wilder does.
pub fn rsi(closes: &[f64], period: usize) -> Line {
    let mut result = vec![None; closes.len()];
    if period == 0 {
        return result;
    }
    let length = period as f64;
    let (mut gains, mut losses) = (0.0, 0.0);
    for index in 1..closes.len() {
        let change = closes[index] - closes[index - 1];
        let (gain, loss) = (change.max(0.0), (-change).max(0.0));
        if index <= period {
            gains += gain / length;
            losses += loss / length;
        } else {
            gains = (gains * (length - 1.0) + gain) / length;
            losses = (losses * (length - 1.0) + loss) / length;
        }
        if index >= period {
            result[index] = Some(if losses == 0.0 {
                100.0
            } else {
                100.0 - 100.0 / (1.0 + gains / losses)
            });
        }
    }
    result
}

pub fn macd(closes: &[f64], fast: usize, slow: usize, signal_period: usize) -> Macd {
    let line: Line = ema(closes, fast)
        .into_iter()
        .zip(ema(closes, slow))
        .map(|(fast, slow)| Some(fast? - slow?))
        .collect();
    // The signal is the average of the values of the line that exist.
    let start = line.iter().position(Option::is_some).unwrap_or(line.len());
    let known: Vec<f64> = line[start..].iter().copied().flatten().collect();
    let mut signal = vec![None; start];
    signal.extend(ema(&known, signal_period));
    signal.resize(line.len(), None);
    let histogram = line
        .iter()
        .zip(&signal)
        .map(|(line, signal)| Some((*line)? - (*signal)?))
        .collect();
    Macd {
        macd: line,
        signal,
        histogram,
    }
}

/// Smoothed stochastic oscillator: the raw value over `period` bars, averaged over
/// `smooth_k` for %K, and %K averaged over `smooth_d` for %D.
pub fn stochastic(
    highs: &[f64],
    lows: &[f64],
    closes: &[f64],
    period: usize,
    smooth_k: usize,
    smooth_d: usize,
) -> Stochastic {
    let length = closes.len().min(highs.len()).min(lows.len());
    let mut raw: Line = vec![None; length];
    if period > 0 {
        for index in period.saturating_sub(1)..length {
            let window = index + 1 - period..=index;
            let high = highs[window.clone()]
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let low = lows[window].iter().copied().fold(f64::INFINITY, f64::min);
            raw[index] = Some(if high == low {
                50.0
            } else {
                (closes[index] - low) / (high - low) * 100.0
            });
        }
    }
    let k = average_known(&raw, smooth_k);
    let d = average_known(&k, smooth_d);
    Stochastic { k, d }
}

/// Simple average of the last `period` values, defined once all of them are.
fn average_known(line: &Line, period: usize) -> Line {
    let mut result = vec![None; line.len()];
    if period == 0 {
        return result;
    }
    for index in period.saturating_sub(1)..line.len() {
        let window = &line[index + 1 - period..=index];
        if window.iter().all(Option::is_some) {
            result[index] = Some(window.iter().flatten().sum::<f64>() / period as f64);
        }
    }
    result
}

/// Average true range, smoothed as Wilder does.
pub fn atr(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Line {
    let length = closes.len().min(highs.len()).min(lows.len());
    let mut result = vec![None; length];
    if period == 0 || length <= period {
        return result;
    }
    let range = |index: usize| {
        if index == 0 {
            return highs[0] - lows[0];
        }
        let previous = closes[index - 1];
        (highs[index] - lows[index])
            .max((highs[index] - previous).abs())
            .max((lows[index] - previous).abs())
    };
    let size = period as f64;
    let mut value = (1..=period).map(range).sum::<f64>() / size;
    result[period] = Some(value);
    for (index, slot) in result.iter_mut().enumerate().skip(period + 1) {
        value = (value * (size - 1.0) + range(index)) / size;
        *slot = Some(value);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSES: [f64; 20] = [
        44.34, 44.09, 44.15, 43.61, 44.33, 44.83, 45.10, 45.42, 45.84, 46.08, 45.89, 46.03, 45.61,
        46.28, 46.28, 46.00, 46.03, 46.41, 46.22, 45.64,
    ];

    fn expect(line: &Line, index: usize, value: f64) {
        let found = line[index].unwrap();
        assert!(
            (found - value).abs() < 1e-4,
            "index {index}: {found} instead of {value}"
        );
    }

    #[test]
    fn simple_moving_average() {
        let line = sma(&CLOSES, 5);
        assert!(line[3].is_none());
        expect(&line, 4, 44.1040);
        expect(&line, 19, 46.0600);
    }

    #[test]
    fn exponential_moving_average() {
        let line = ema(&CLOSES, 10);
        assert!(line[8].is_none());
        expect(&line, 9, 44.7790);
        expect(&line, 19, 45.8704);
    }

    #[test]
    fn bollinger_bands() {
        let bands = bollinger(&CLOSES, 20, 2.0);
        expect(&bands.upper, 19, 47.1153);
        expect(&bands.middle, 19, 45.4090);
        expect(&bands.lower, 19, 43.7027);
    }

    #[test]
    fn relative_strength_index() {
        let line = rsi(&CLOSES, 14);
        assert!(line[13].is_none());
        expect(&line, 14, 70.4641);
        expect(&line, 19, 57.9150);
        assert_eq!(rsi(&[1.0, 2.0, 3.0], 2)[2], Some(100.0));
    }

    #[test]
    fn moving_average_convergence_divergence() {
        let result = macd(&CLOSES, 3, 6, 4);
        expect(&result.macd, 19, -0.0635);
        expect(&result.signal, 19, 0.0417);
        expect(&result.histogram, 19, -0.1053);
        assert_eq!(result.signal.iter().position(Option::is_some), Some(8));
        assert_eq!(result.signal.len(), CLOSES.len());
    }

    const HIGHS: [f64; 20] = [
        44.84, 44.69, 44.85, 44.11, 44.93, 45.53, 45.60, 46.02, 46.54, 46.58, 46.49, 46.73, 46.11,
        46.88, 46.98, 46.50, 46.63, 47.11, 46.72, 46.24,
    ];
    const LOWS: [f64; 20] = [
        43.94, 43.49, 43.75, 43.01, 43.93, 44.23, 44.70, 44.82, 45.44, 45.48, 45.49, 45.43, 45.21,
        45.68, 45.88, 45.40, 45.63, 45.81, 45.82, 45.04,
    ];

    fn expect_close(line: &Line, index: usize, value: f64) {
        let found = line[index].unwrap();
        assert!(
            (found - value).abs() < 1e-3,
            "index {index}: {found} instead of {value}"
        );
    }

    #[test]
    fn smoothed_stochastic() {
        let result = stochastic(&HIGHS, &LOWS, &CLOSES, 14, 3, 3);
        expect_close(&result.k, 15, 80.726);
        expect_close(&result.k, 19, 62.030);
        expect_close(&result.d, 17, 78.367);
        expect_close(&result.d, 19, 70.957);
        assert_eq!(result.k.iter().position(Option::is_some), Some(15));
        assert_eq!(result.d.iter().position(Option::is_some), Some(17));
        assert_eq!(result.k.len(), CLOSES.len());
    }

    #[test]
    fn stochastic_of_a_flat_series_is_in_the_middle() {
        let flat = [10.0; 20];
        let result = stochastic(&flat, &flat, &flat, 14, 3, 3);
        assert_eq!(result.k[19], Some(50.0));
        assert_eq!(result.d[19], Some(50.0));
    }

    #[test]
    fn average_true_range() {
        let line = atr(&HIGHS, &LOWS, &CLOSES, 14);
        expect_close(&line, 14, 1.139);
        expect_close(&line, 19, 1.128);
        assert_eq!(line.iter().position(Option::is_some), Some(14));
        assert!(atr(&HIGHS[..10], &LOWS[..10], &CLOSES[..10], 14)
            .iter()
            .all(Option::is_none));
    }

    #[test]
    fn short_series_give_no_value() {
        assert!(ema(&CLOSES[..3], 5).iter().all(Option::is_none));
        assert!(macd(&CLOSES[..3], 12, 26, 9)
            .signal
            .iter()
            .all(Option::is_none));
        assert!(sma(&[], 5).is_empty());
    }
}
