//! How much the portfolio moves (PLAN-4 § 5.7): from its value of each day, without the effect
//! of the money put in, and from the daily closes of what is held.

use std::collections::BTreeMap;

use chrono::{Months, NaiveDate};
use serde::Serialize;

use crate::domain::bilan::{self, Group};
use crate::domain::perf::end_of_day;

/// Below this number of days, nothing is measured.
pub const MIN_DAYS: usize = 60;
/// Days of trading in a year, and days of a market that never closes.
pub const MARKET_YEAR: f64 = 252.0;
pub const CRYPTO_YEAR: f64 = 365.0;
/// Lines of the matrix of correlations.
const MATRIX: usize = 10;

/// What the portfolio did from one day to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayReturn {
    pub previous: NaiveDate,
    pub day: NaiveDate,
    /// 0.01 for 1 %.
    pub value: f64,
}

/// `r = (V − F) / V of the day before − 1`, `F` being what came in or out between the two
/// closes: purchases, less sales and dividends. `points` are the values at each close, in
/// order; `flows` are `(unix seconds, amount)`. A day after nothing was held is left out.
pub fn daily_returns(points: &[(NaiveDate, f64)], flows: &[(i64, f64)]) -> Vec<DayReturn> {
    let mut flows = flows.to_vec();
    flows.sort_by_key(|(ts, _)| *ts);
    let mut next = 0;
    let mut returns = Vec::new();
    for pair in points.windows(2) {
        let ((previous, before), (day, value)) = (pair[0], pair[1]);
        let (start, end) = (end_of_day(previous), end_of_day(day));
        let mut flow = 0.0;
        while next < flows.len() && flows[next].0 <= end {
            if flows[next].0 > start {
                flow += flows[next].1;
            }
            next += 1;
        }
        if before > 1e-9 {
            returns.push(DayReturn {
                previous,
                day,
                value: (value - flow) / before - 1.0,
            });
        }
    }
    returns
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// Sum of the products of the gaps to the means.
fn products(a: &[f64], b: &[f64]) -> f64 {
    let (mean_a, mean_b) = (mean(a), mean(b));
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - mean_a) * (y - mean_b))
        .sum()
}

/// Standard deviation of the daily returns brought to a year, in percent.
pub fn volatility(returns: &[f64], days_per_year: f64) -> Option<f64> {
    (returns.len() > 1).then(|| {
        let variance = products(returns, returns) / (returns.len() - 1) as f64;
        variance.sqrt() * days_per_year.sqrt() * 100.0
    })
}

/// `(beta, correlation)` of the first of each pair against the second.
pub fn against(pairs: &[(f64, f64)]) -> Option<(f64, f64)> {
    if pairs.len() < 2 {
        return None;
    }
    let (own, index): (Vec<f64>, Vec<f64>) = pairs.iter().copied().unzip();
    let together = products(&own, &index);
    let (own, index) = (products(&own, &own), products(&index, &index));
    (own > 0.0 && index > 0.0).then(|| (together / index, together / (own * index).sqrt()))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drawdown {
    /// In percent, below zero.
    pub pct: f64,
    pub peak: NaiveDate,
    pub trough: NaiveDate,
    /// Absent while the summit has not been reached again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovered: Option<NaiveDate>,
}

/// The largest fall from a summit of the compounded returns.
pub fn drawdown(returns: &[DayReturn]) -> Option<Drawdown> {
    const SAME: f64 = 1.0 - 1e-9;
    let first = returns.first()?;
    let mut level = 1.0;
    let (mut summit, mut summit_day) = (level, first.previous);
    // The worst fall: its depth, its summit and the days.
    let mut worst: Option<(f64, f64, NaiveDate, NaiveDate)> = None;
    let mut recovered = None;
    for step in returns {
        level *= (1.0 + step.value).max(0.0);
        if let Some((_, reached, _, _)) = worst {
            if recovered.is_none() && level >= reached * SAME {
                recovered = Some(step.day);
            }
        }
        if level >= summit * SAME {
            summit = level.max(summit);
            summit_day = step.day;
            continue;
        }
        let depth = level / summit - 1.0;
        if worst.is_none_or(|(held, _, _, _)| depth < held) {
            worst = Some((depth, summit, summit_day, step.day));
            recovered = None;
        }
    }
    worst.map(|(depth, _, peak, trough)| Drawdown {
        pct: depth * 100.0,
        peak,
        trough,
        recovered,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extreme {
    pub day: NaiveDate,
    pub pct: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Stats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volatility: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawdown: Option<Drawdown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beta: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correlation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst: Option<Extreme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best: Option<Extreme>,
}

/// The indicators of the portfolio over `returns`; nothing below `MIN_DAYS`.
fn stats(returns: &[DayReturn], index: &BTreeMap<NaiveDate, f64>, days_per_year: f64) -> Stats {
    if returns.len() < MIN_DAYS {
        return Stats::default();
    }
    let values: Vec<f64> = returns.iter().map(|step| step.value).collect();
    // The index over the same days, on the days it traded.
    let pairs: Vec<(f64, f64)> = returns
        .iter()
        .filter_map(|step| {
            let close = index.get(&step.day)?;
            let (_, before) = index.range(..=step.previous).next_back()?;
            Some((step.value, close / before - 1.0))
        })
        .collect();
    let market = (pairs.len() >= MIN_DAYS).then(|| against(&pairs)).flatten();
    let extreme = |step: &DayReturn| Extreme {
        day: step.day,
        pct: step.value * 100.0,
    };
    let by_value = |a: &&DayReturn, b: &&DayReturn| a.value.total_cmp(&b.value);
    Stats {
        volatility: volatility(&values, days_per_year),
        drawdown: drawdown(returns),
        beta: market.map(|(beta, _)| beta),
        correlation: market.map(|(_, correlation)| correlation),
        worst: returns.iter().min_by(by_value).map(extreme),
        best: returns.iter().max_by(by_value).map(extreme),
    }
}

/// The returns of two series between the days both have a close.
fn common_returns(a: &BTreeMap<NaiveDate, f64>, b: &BTreeMap<NaiveDate, f64>) -> Vec<(f64, f64)> {
    let both: Vec<(f64, f64)> = a
        .iter()
        .filter_map(|(day, close)| Some((*close, *b.get(day)?)))
        .collect();
    both.windows(2)
        .filter(|pair| pair[0].0 > 0.0 && pair[0].1 > 0.0)
        .map(|pair| (pair[1].0 / pair[0].0 - 1.0, pair[1].1 / pair[0].1 - 1.0))
        .collect()
}

/// One instrument held, whatever the number of accounts.
#[derive(Debug, Clone, Default)]
pub struct LineInput {
    pub isin: String,
    pub name: String,
    pub value: f64,
    /// Currency of its main quotation.
    pub currency: Option<String>,
    pub crypto: bool,
    /// Daily closes of the chosen exchange over the last year.
    pub closes: BTreeMap<NaiveDate, f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRisk {
    pub isin: String,
    pub name: String,
    pub weight_pct: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volatility: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beta: Option<f64>,
    /// Weight × beta of the line ÷ beta of the portfolio, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contribution_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Matrix {
    pub names: Vec<String>,
    pub values: Vec<Vec<Option<f64>>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Risk {
    pub year: Stats,
    pub all: Stats,
    pub lines_held: usize,
    /// 1 ÷ the sum of the squared weights.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_lines: Option<f64>,
    pub top5_pct: f64,
    pub currencies: Vec<Group>,
    /// The largest first.
    pub lines: Vec<LineRisk>,
    pub correlations: Matrix,
}

pub struct Input<'a> {
    /// Value of the portfolio at each close, in order.
    pub points: &'a [(NaiveDate, f64)],
    /// Purchases count positive, sales and dividends negative.
    pub flows: &'a [(i64, f64)],
    /// Daily closes of the index of the world.
    pub index: &'a BTreeMap<NaiveDate, f64>,
    pub lines: Vec<LineInput>,
    pub days_per_year: f64,
    pub today: NaiveDate,
}

/// `None` below `MIN_DAYS` days of returns.
pub fn measure(input: Input) -> Option<Risk> {
    let returns = daily_returns(input.points, input.flows);
    if returns.len() < MIN_DAYS {
        return None;
    }
    let since = input
        .today
        .checked_sub_months(Months::new(12))
        .unwrap_or(input.today);
    let recent = returns.partition_point(|step| step.day <= since);
    let year = stats(&returns[recent..], input.index, input.days_per_year);
    let all = stats(&returns, input.index, input.days_per_year);

    let mut held = input.lines;
    held.retain(|line| line.value > 0.0);
    held.sort_by(|a, b| b.value.total_cmp(&a.value).then(a.name.cmp(&b.name)));
    let total: f64 = held.iter().map(|line| line.value).sum();
    let weights: Vec<f64> = held.iter().map(|line| line.value / total).collect();
    let squares: f64 = weights.iter().map(|weight| weight * weight).sum();

    let index: BTreeMap<NaiveDate, f64> = input
        .index
        .range(since..)
        .map(|(day, close)| (*day, *close))
        .collect();
    let portfolio_beta = year.beta.filter(|beta| beta.abs() > 1e-9);
    let lines = held
        .iter()
        .zip(&weights)
        .map(|(line, weight)| {
            let own: Vec<f64> = common_returns(&line.closes, &line.closes)
                .into_iter()
                .map(|(value, _)| value)
                .collect();
            let per_year = if line.crypto {
                CRYPTO_YEAR
            } else {
                MARKET_YEAR
            };
            let pairs = common_returns(&line.closes, &index);
            let beta = (pairs.len() >= MIN_DAYS)
                .then(|| against(&pairs))
                .flatten()
                .map(|(beta, _)| beta);
            LineRisk {
                isin: line.isin.clone(),
                name: line.name.clone(),
                weight_pct: weight * 100.0,
                volatility: (own.len() >= MIN_DAYS)
                    .then(|| volatility(&own, per_year))
                    .flatten(),
                beta,
                contribution_pct: beta
                    .zip(portfolio_beta)
                    .map(|(own, all)| weight * own / all * 100.0),
            }
        })
        .collect();

    let largest = &held[..held.len().min(MATRIX)];
    let values = largest
        .iter()
        .map(|a| {
            largest
                .iter()
                .map(|b| {
                    let pairs = common_returns(&a.closes, &b.closes);
                    (pairs.len() >= MIN_DAYS)
                        .then(|| against(&pairs))
                        .flatten()
                        .map(|(_, correlation)| correlation)
                })
                .collect()
        })
        .collect();

    Some(Risk {
        year,
        all,
        lines_held: held.len(),
        effective_lines: (squares > 0.0).then(|| 1.0 / squares),
        top5_pct: weights.iter().take(5).sum::<f64>() * 100.0,
        currencies: bilan::group(
            held.iter()
                .map(|line| {
                    let currency = line.currency.clone();
                    (
                        currency.unwrap_or_else(|| "Inconnue".to_owned()),
                        line.value,
                    )
                })
                .collect(),
        ),
        correlations: Matrix {
            names: largest.iter().map(|line| line.name.clone()).collect(),
            values,
        },
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Days;

    fn day(number: u64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Days::new(number)
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    fn steps(values: &[f64]) -> Vec<DayReturn> {
        (0..)
            .zip(values)
            .map(|(n, value)| DayReturn {
                previous: day(n),
                day: day(n + 1),
                value: *value,
            })
            .collect()
    }

    #[test]
    fn money_put_in_or_taken_out_is_not_a_return() {
        let noon = |number| end_of_day(day(number)) - 43_200;
        let points = [
            (day(1), 1000.0),
            // 500 bought, at a price that did not move.
            (day(2), 1500.0),
            // 300 sold and a dividend of 50.
            (day(3), 1200.0),
            // 1 %.
            (day(4), 1212.0),
        ];
        let flows = [(noon(2), 500.0), (noon(3), -300.0), (noon(3), -50.0)];
        let returns = daily_returns(&points, &flows);
        assert!(near(returns[0].value, 0.0), "{returns:?}");
        // (1200 + 350) / 1500 - 1
        assert!(near(returns[1].value, 1550.0 / 1500.0 - 1.0), "{returns:?}");
        assert!(near(returns[2].value, 0.01), "{returns:?}");
    }

    #[test]
    fn leaves_out_the_days_after_nothing_was_held() {
        let points = [(day(1), 0.0), (day(2), 100.0), (day(3), 110.0)];
        let returns = daily_returns(&points, &[(end_of_day(day(2)) - 60, 100.0)]);
        assert_eq!(returns.len(), 1);
        assert_eq!(returns[0].day, day(3));
    }

    #[test]
    fn brings_the_standard_deviation_to_a_year() {
        // Mean 0, sum of squares 0.0004, over 3.
        let values = [0.01, -0.01, 0.01, -0.01];
        let expected = (0.0004_f64 / 3.0).sqrt() * 252.0_f64.sqrt() * 100.0;
        assert!(near(volatility(&values, MARKET_YEAR).unwrap(), expected));
        assert_eq!(volatility(&values[..1], MARKET_YEAR), None);
    }

    #[test]
    fn finds_the_worst_fall_and_the_return_to_the_summit() {
        // 1.1, 0.88, 0.792, 0.9504, 1.14048
        let fall = drawdown(&steps(&[0.1, -0.2, -0.1, 0.2, 0.2])).unwrap();
        assert!(near(fall.pct, -28.0), "{fall:?}");
        assert_eq!((fall.peak, fall.trough), (day(1), day(3)));
        assert_eq!(fall.recovered, Some(day(5)));
        let open = drawdown(&steps(&[0.1, -0.2])).unwrap();
        assert_eq!(open.recovered, None);
        // A later fall, less deep, does not erase the dates of the worst one.
        let twice = drawdown(&steps(&[-0.5, 1.0, -0.1])).unwrap();
        assert!(near(twice.pct, -50.0), "{twice:?}");
        assert_eq!(twice.recovered, Some(day(2)));
        assert_eq!(drawdown(&steps(&[0.1, 0.1])), None);
    }

    #[test]
    fn measures_the_beta_and_the_correlation() {
        let double = [(0.02, 0.01), (-0.04, -0.02), (0.06, 0.03)];
        let (beta, correlation) = against(&double).unwrap();
        assert!(
            near(beta, 2.0) && near(correlation, 1.0),
            "{beta} {correlation}"
        );
        let against_it = [(-0.01, 0.01), (0.02, -0.02), (-0.03, 0.03)];
        let (beta, correlation) = against(&against_it).unwrap();
        assert!(near(beta, -1.0) && near(correlation, -1.0));
        // An index that does not move gives nothing.
        assert_eq!(against(&[(0.01, 0.0), (0.02, 0.0)]), None);
    }

    /// Closes that go up 2 % and down 1 % in turn, times `scale`.
    fn closes(days: u64, scale: f64) -> BTreeMap<NaiveDate, f64> {
        let mut close = 100.0;
        (0..days)
            .map(|n| {
                let step = if n % 2 == 0 { 0.02 } else { -0.01 };
                close *= 1.0 + step * scale;
                (day(n), close)
            })
            .collect()
    }

    fn line(name: &str, value: f64, closes: BTreeMap<NaiveDate, f64>) -> LineInput {
        LineInput {
            isin: name.into(),
            name: name.into(),
            value,
            currency: Some("EUR".into()),
            crypto: false,
            closes,
        }
    }

    #[test]
    fn needs_sixty_days_of_returns() {
        let index = closes(100, 1.0);
        let points: Vec<(NaiveDate, f64)> = closes(61, 1.0).into_iter().collect();
        let input = |points| Input {
            points,
            flows: &[],
            index: &index,
            lines: Vec::new(),
            days_per_year: MARKET_YEAR,
            today: day(100),
        };
        // 61 values make 60 returns.
        assert!(measure(input(&points)).is_some());
        assert!(measure(input(&points[1..])).is_none());
    }

    #[test]
    fn measures_the_lines_and_their_concentration() {
        let index = closes(100, 1.0);
        // The portfolio moves twice as much as the index.
        let points: Vec<(NaiveDate, f64)> = closes(100, 2.0).into_iter().collect();
        let mut dollars = line("B", 100.0, closes(100, 2.0));
        dollars.currency = Some("USD".into());
        let risk = measure(Input {
            points: &points,
            flows: &[],
            index: &index,
            lines: vec![
                dollars,
                line("A", 300.0, closes(100, 1.0)),
                // Too short to be measured.
                line("C", 100.0, closes(30, 1.0)),
            ],
            days_per_year: MARKET_YEAR,
            today: day(100),
        })
        .unwrap();
        assert!(near(risk.year.beta.unwrap(), 2.0), "{:?}", risk.year);
        assert!(near(risk.all.correlation.unwrap(), 1.0));
        assert_eq!(risk.lines_held, 3);
        // Weights 0.6, 0.2, 0.2.
        assert!(near(risk.effective_lines.unwrap(), 1.0 / 0.44));
        assert!(near(risk.top5_pct, 100.0));
        assert_eq!(risk.currencies[0].label, "EUR");
        assert!(near(risk.currencies[1].value, 100.0));
        let a = &risk.lines[0];
        assert_eq!(a.name, "A");
        assert!(near(a.beta.unwrap(), 1.0));
        // 0.6 x 1 / 2
        assert!(near(a.contribution_pct.unwrap(), 30.0), "{a:?}");
        let short = &risk.lines[2];
        assert!(short.beta.is_none() && short.volatility.is_none());
        assert!(near(risk.correlations.values[0][1].unwrap(), 1.0));
        assert_eq!(risk.correlations.values[0][2], None);
    }
}
