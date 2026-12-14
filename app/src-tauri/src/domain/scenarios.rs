//! The user's own three scenarios (PLAN-5 § 5.3): what their prices and probabilities amount
//! to at a given price. Price moves only: no dividend, tax, exchange rate or fee.

use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// Probabilities are counted in basis points: 10 000 is certainty.
pub const WHOLE: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Code {
    Low,
    Mid,
    High,
}

pub const CODES: [Code; 3] = [Code::Low, Code::Mid, Code::High];

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Mid => "MID",
            Self::High => "HIGH",
        }
    }
}

/// One scenario as typed: a final price, or a future EPS and the multiple chosen for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub price: Option<f64>,
    pub eps: Option<f64>,
    pub multiple: Option<f64>,
    pub probability_bp: u32,
    #[serde(default)]
    pub reason: Option<String>,
}

impl Case {
    /// The final price: the product when both its parts are given, else the price typed.
    pub fn final_price(&self) -> Option<f64> {
        match (self.eps, self.multiple) {
            (Some(eps), Some(multiple)) => Some(eps * multiple),
            _ => self.price,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub code: Code,
    pub price: f64,
    /// From the reference price to this one.
    pub change_pct: f64,
    /// The multiple of this EPS at the reference price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implied_multiple: Option<f64>,
}

/// Where the reference price stands against the three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Standing {
    /// The lowest scenario is under the price.
    Downside,
    /// The lowest scenario is the price itself.
    FloorAtPrice,
    /// All three are above the price.
    AllAbove,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub lines: Vec<Line>,
    /// The probability-weighted value: also the price at which the expected move is zero.
    pub value: f64,
    pub expected_pct: f64,
    /// Sum of the probabilities of the scenarios strictly under the price.
    pub loss_probability_bp: u32,
    pub standing: Standing,
    pub low_change_pct: f64,
}

fn invalid(text: &str) -> AppError {
    AppError::Invalid(text.into())
}

/// The three final prices and their probabilities, checked. Nothing is normalised.
pub fn checked(cases: &[Case]) -> Result<[f64; 3], AppError> {
    if cases.len() != CODES.len() {
        return Err(invalid("Il faut les trois scénarios."));
    }
    let mut prices = [0.0; 3];
    for (price, case) in prices.iter_mut().zip(cases) {
        if case.eps.is_some_and(|eps| !eps.is_finite() || eps <= 0.0) {
            return Err(invalid(
                "Le BPA futur doit être positif ; sinon saisis le prix.",
            ));
        }
        if case
            .multiple
            .is_some_and(|multiple| !multiple.is_finite() || multiple < 0.0)
        {
            return Err(invalid("Le multiple doit être positif."));
        }
        *price = case
            .final_price()
            .filter(|price| price.is_finite() && *price >= 0.0 && *price < 1e12)
            .ok_or_else(|| invalid("Chaque scénario demande un prix final, positif ou nul."))?;
        if case.probability_bp > WHOLE {
            return Err(invalid("Une probabilité va de 0 à 100 %."));
        }
        if case.reason.as_ref().is_some_and(|text| text.len() > 2_000) {
            return Err(invalid("La justification est trop longue."));
        }
    }
    if !(prices[0] <= prices[1] && prices[1] <= prices[2]) {
        return Err(invalid(
            "Les prix doivent aller du pessimiste à l'optimiste sans redescendre.",
        ));
    }
    let total: u64 = cases
        .iter()
        .map(|case| u64::from(case.probability_bp))
        .sum();
    if total != u64::from(WHOLE) {
        let written = |bp: u64| format!("{}", bp as f64 / 100.0).replace('.', ",");
        return Err(AppError::Invalid(format!(
            "Les probabilités font {} % au lieu de 100 %.",
            written(total)
        )));
    }
    Ok(prices)
}

/// What the scenarios amount to at `price`.
pub fn evaluate(cases: &[Case], price: f64) -> Result<Outcome, AppError> {
    if !(price.is_finite() && price > 0.0) {
        return Err(invalid("Le cours de référence doit être positif."));
    }
    let finals = checked(cases)?;
    let change = |to: f64| (to / price - 1.0) * 100.0;
    let lines: Vec<Line> = CODES
        .iter()
        .zip(finals)
        .zip(cases)
        .map(|((&code, final_price), case)| Line {
            code,
            price: final_price,
            change_pct: change(final_price),
            implied_multiple: case.multiple.and(case.eps).map(|eps| price / eps),
        })
        .collect();
    // In basis points until the end, so that the sum stays exact.
    let value = finals
        .iter()
        .zip(cases)
        .map(|(final_price, case)| final_price * f64::from(case.probability_bp))
        .sum::<f64>()
        / f64::from(WHOLE);
    let loss_probability_bp = finals
        .iter()
        .zip(cases)
        .filter(|(final_price, _)| **final_price < price)
        .map(|(_, case)| case.probability_bp)
        .sum();
    let standing = if finals[0] < price {
        Standing::Downside
    } else if finals[0] > price {
        Standing::AllAbove
    } else {
        Standing::FloorAtPrice
    };
    Ok(Outcome {
        value,
        expected_pct: change(value),
        loss_probability_bp,
        standing,
        low_change_pct: change(finals[0]),
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn case(price: f64, probability_bp: u32) -> Case {
        Case {
            price: Some(price),
            eps: None,
            multiple: None,
            probability_bp,
            reason: None,
        }
    }

    fn example() -> Vec<Case> {
        vec![case(80.0, 2_000), case(120.0, 5_000), case(150.0, 3_000)]
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.005, "{actual} ≠ {expected}");
    }

    #[test]
    fn gives_the_figures_of_the_example() {
        let at_100 = evaluate(&example(), 100.0).unwrap();
        close(at_100.value, 121.0);
        close(at_100.expected_pct, 21.0);
        assert_eq!(at_100.loss_probability_bp, 2_000);
        close(at_100.low_change_pct, -20.0);
        assert_eq!(at_100.standing, Standing::Downside);
        let at_140 = evaluate(&example(), 140.0).unwrap();
        close(at_140.expected_pct, -13.57);
        assert_eq!(at_140.loss_probability_bp, 7_000);
        // At the central price, that case is no loss.
        let at_120 = evaluate(&example(), 120.0).unwrap();
        assert_eq!(at_120.loss_probability_bp, 2_000);
        close(at_120.lines[1].change_pct, 0.0);
        // The targets never move with the price.
        assert_eq!(at_140.lines[2].price, 150.0);
    }

    #[test]
    fn tells_apart_a_floor_at_the_price_and_above_it() {
        assert_eq!(
            evaluate(&example(), 80.0).unwrap().standing,
            Standing::FloorAtPrice
        );
        let above = evaluate(&example(), 70.0).unwrap();
        assert_eq!(above.standing, Standing::AllAbove);
        assert_eq!(above.loss_probability_bp, 0);
    }

    #[test]
    fn accepts_zero_certainty_and_equal_targets() {
        let zero = vec![case(0.0, 10_000), case(0.0, 0), case(0.0, 0)];
        let outcome = evaluate(&zero, 10.0).unwrap();
        close(outcome.expected_pct, -100.0);
        assert_eq!(outcome.loss_probability_bp, 10_000);
    }

    #[test]
    fn refuses_what_does_not_add_up() {
        let short = vec![case(80.0, 2_000), case(120.0, 5_000), case(150.0, 2_999)];
        let why = evaluate(&short, 100.0).unwrap_err().to_string();
        assert!(why.contains("99,99 %"), "{why}");
        let unordered = vec![case(130.0, 2_000), case(120.0, 5_000), case(150.0, 3_000)];
        assert!(evaluate(&unordered, 100.0).is_err());
        let mut empty = example();
        empty[1].price = None;
        assert!(evaluate(&empty, 100.0).is_err());
        for price in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(evaluate(&example(), price).is_err());
        }
        assert!(evaluate(&example()[..2], 100.0).is_err());
        let mut infinite = example();
        infinite[2].price = Some(f64::INFINITY);
        assert!(evaluate(&infinite, 100.0).is_err());
    }

    #[test]
    fn builds_a_target_from_earnings_and_a_multiple() {
        let mut cases = example();
        cases[1] = Case {
            price: None,
            eps: Some(5.0),
            multiple: Some(24.0),
            probability_bp: 5_000,
            reason: None,
        };
        let outcome = evaluate(&cases, 100.0).unwrap();
        close(outcome.lines[1].price, 120.0);
        close(outcome.lines[1].implied_multiple.unwrap(), 20.0);
        cases[1].eps = Some(-1.0);
        assert!(evaluate(&cases, 100.0).is_err());
    }
}
