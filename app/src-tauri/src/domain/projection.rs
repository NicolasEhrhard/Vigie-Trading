//! Compound growth with monthly payments (PLAN-6 § 5.1 and § 5.2). Hypotheses only: nothing
//! here is a forecast. Rates are yearly, in percent; payments are made at the end of each month.

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

/// The monthly rate equivalent to a yearly one.
pub fn monthly_rate(yearly_pct: f64) -> f64 {
    (1.0 + yearly_pct / 100.0).powf(1.0 / 12.0) - 1.0
}

/// Value after `months` from `start`, with `monthly` paid at the end of each month.
pub fn grow(start: f64, yearly_pct: f64, monthly: f64, months: u32) -> f64 {
    let m = monthly_rate(yearly_pct);
    let n = f64::from(months);
    if m.abs() < 1e-12 {
        return start + monthly * n;
    }
    let factor = (1.0 + m).powf(n);
    start * factor + monthly * (factor - 1.0) / m
}

/// What a fund becomes in `years` without its yearly fees and with them: the fees are taken
/// each year from what it would have earned, `(1 + r) × (1 − t)`, spread evenly over the months.
pub fn with_and_without_fees(
    value: f64,
    ter_pct: f64,
    yearly_pct: f64,
    monthly: f64,
    years: u32,
) -> (f64, f64) {
    let months = years * 12;
    let without = grow(value, yearly_pct, monthly, months);
    let net = ((1.0 + yearly_pct / 100.0) * (1.0 - ter_pct / 100.0) - 1.0) * 100.0;
    (without, grow(value, net, monthly, months))
}

/// What an amount paid each year, spread over the months, would have become in `years`.
pub fn yearly_outflow_cost(yearly: f64, yearly_pct: f64, years: u32) -> f64 {
    grow(0.0, yearly_pct, yearly / 12.0, years * 12)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn the_cost_of_fees_over_thirty_years() {
        // PLAN-6 § 5.1.
        for (ter, with, cost) in [
            (0.20, 40_700.08, 2_519.35),
            (0.12, 41_690.30, 1_529.13),
            (0.07, 42_320.97, 898.46),
        ] {
            let (without, net) = with_and_without_fees(10_000.0, ter, 5.0, 0.0, 30);
            assert!(near(without, 43_219.42), "{without}");
            assert!(near(net, with), "{ter}: {net}");
            assert!(near(without - net, cost), "{ter}: {}", without - net);
        }
    }

    #[test]
    fn no_time_no_cost_and_a_fall_costs_less() {
        let (without, net) = with_and_without_fees(10_000.0, 0.2, 5.0, 0.0, 0);
        assert_eq!(without, net);
        let (down, down_net) = with_and_without_fees(10_000.0, 0.2, -3.0, 0.0, 30);
        let (up, up_net) = with_and_without_fees(10_000.0, 0.2, 5.0, 0.0, 30);
        assert!(down - down_net > 0.0 && down - down_net < up - up_net);
    }

    #[test]
    fn order_fees_grow_like_payments() {
        assert!(near(yearly_outflow_cost(12.0, 0.0, 30), 360.0));
        assert!(yearly_outflow_cost(12.0, 5.0, 30) > 360.0);
    }
}

// ---- Payments and withdrawals, year by year (PLAN-6 § 5.2, revised) ----

/// What the user types: amounts in euros, years civil, rate in percent per year.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub monthly: f64,
    /// Last year of the monthly payments, included.
    pub pay_until: i32,
    /// Withdrawn each year, spread over the months.
    pub yearly_withdrawal: f64,
    /// First year of the withdrawals.
    pub withdraw_from: i32,
    pub rate: f64,
    /// Last year shown, included.
    pub horizon: i32,
    #[serde(default)]
    pub objective: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Year {
    pub year: i32,
    /// Months of the year simulated: fewer than twelve for the current one.
    pub months: u32,
    pub start: f64,
    pub paid: f64,
    pub withdrawn: f64,
    pub gains: f64,
    pub end: f64,
    /// Starting value plus payments less withdrawals, since the start.
    pub paid_net: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub rate: f64,
    pub years: Vec<Year>,
    /// Year the withdrawals empty the portfolio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhausted: Option<i32>,
}

/// Month by month from the month after `today` to December of the horizon: the gain of the
/// month, then the payment, then a twelfth of the yearly withdrawal, never more than what is left.
pub fn simulate(start: f64, plan: &Plan, rate: f64, withdrawals: bool, today: NaiveDate) -> Run {
    let m = monthly_rate(rate);
    let (mut year, mut month) = (today.year(), today.month());
    let mut value = start;
    let mut paid_net = start;
    let mut exhausted = None;
    let mut years: Vec<Year> = Vec::new();
    loop {
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
        if year > plan.horizon {
            break;
        }
        if years.last().is_none_or(|last| last.year != year) {
            years.push(Year {
                year,
                months: 0,
                start: value,
                paid: 0.0,
                withdrawn: 0.0,
                gains: 0.0,
                end: value,
                paid_net,
            });
        }
        let row = years.last_mut().expect("une année vient d'être ajoutée");
        let gain = value * m;
        value += gain;
        row.gains += gain;
        let paid = if year <= plan.pay_until {
            plan.monthly
        } else {
            0.0
        };
        value += paid;
        row.paid += paid;
        let mut taken = 0.0;
        if withdrawals && year >= plan.withdraw_from && plan.yearly_withdrawal > 0.0 {
            taken = (plan.yearly_withdrawal / 12.0).min(value.max(0.0));
            value -= taken;
            row.withdrawn += taken;
            if value <= 0.005 && exhausted.is_none() {
                exhausted = Some(year);
            }
        }
        value = value.max(0.0);
        row.months += 1;
        row.end = value;
        paid_net += paid - taken;
        row.paid_net = paid_net;
    }
    Run {
        rate,
        years,
        exhausted,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Projection {
    pub start: f64,
    pub today: NaiveDate,
    pub main: Run,
    pub without_withdrawals: Run,
    pub lower: Run,
    pub higher: Run,
    /// First year whose gains cover what is withdrawn that year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covered_from: Option<i32>,
    /// What could be withdrawn each year without lowering the capital, when the withdrawals start.
    pub sustainable: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached_in: Option<i32>,
}

/// The spread shown around the chosen rate, in points.
pub const SPREAD: f64 = 2.0;

pub fn check_plan(plan: &Plan, today: NaiveDate) -> Result<(), String> {
    let numbers = [plan.monthly, plan.yearly_withdrawal, plan.rate];
    if numbers.iter().any(|value| !value.is_finite())
        || plan.objective.is_some_and(|value| !value.is_finite())
    {
        return Err("Un nombre n'est pas lisible.".into());
    }
    if plan.monthly < 0.0 || plan.yearly_withdrawal < 0.0 {
        return Err("Les versements et les retraits ne peuvent pas être négatifs.".into());
    }
    if !(-20.0..=30.0).contains(&plan.rate) {
        return Err("Le rendement doit rester entre -20 % et 30 % par an.".into());
    }
    let year = today.year();
    if plan.horizon <= year || plan.horizon > year + 80 {
        return Err(format!(
            "L'horizon doit être entre {} et {}.",
            year + 1,
            year + 80
        ));
    }
    for given in [plan.pay_until, plan.withdraw_from] {
        if !(year - 1..=year + 80).contains(&given) {
            return Err("Une année n'est pas plausible.".into());
        }
    }
    if plan.objective.is_some_and(|value| value <= 0.0) {
        return Err("L'objectif doit être positif.".into());
    }
    Ok(())
}

pub fn project(start: f64, plan: &Plan, today: NaiveDate) -> Projection {
    let main = simulate(start, plan, plan.rate, true, today);
    let covered_from = main
        .years
        .iter()
        .find(|year| year.withdrawn > 0.0 && year.gains >= year.withdrawn)
        .map(|year| year.year);
    // The value just before the first withdrawal.
    let before = main
        .years
        .iter()
        .find(|year| year.year >= plan.withdraw_from)
        .map_or(start, |year| year.start);
    let reached_in = plan.objective.and_then(|objective| {
        main.years
            .iter()
            .find(|year| year.end >= objective)
            .map(|year| year.year)
    });
    Projection {
        start,
        today,
        without_withdrawals: simulate(start, plan, plan.rate, false, today),
        lower: simulate(start, plan, plan.rate - SPREAD, true, today),
        higher: simulate(start, plan, plan.rate + SPREAD, true, today),
        covered_from,
        sustainable: before * plan.rate.max(0.0) / 100.0,
        reached_in,
        main,
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    fn plan() -> Plan {
        Plan {
            monthly: 300.0,
            pay_until: 2034,
            yearly_withdrawal: 3_000.0,
            withdraw_from: 2027,
            rate: 6.8,
            horizon: 2055,
            objective: Some(150_000.0),
        }
    }

    fn today() -> NaiveDate {
        "2026-12-15".parse().unwrap()
    }

    #[test]
    fn the_example_of_the_mock_up() {
        // maquettes/projection.html: 27 000 €, 300 € a month until 2034, 3 000 € a year from 2027.
        let found = project(27_000.0, &plan(), today());
        let last = found.main.years.last().unwrap();
        assert_eq!(last.year, 2055);
        assert!((last.end - 71_454.0).abs() < 1.0, "{}", last.end);
        assert!((found.without_withdrawals.years.last().unwrap().end - 332_422.0).abs() < 1.0);
        assert_eq!(found.covered_from, Some(2033));
        assert!((found.sustainable - 1_836.0).abs() < 0.01);
        let paid: f64 = found.main.years.iter().map(|year| year.paid).sum();
        assert!((paid - 28_800.0).abs() < 1e-6);
        assert!(found.reached_in.is_none());
        assert!(found.lower.years.last().unwrap().end < last.end);
        assert!(found.higher.years.last().unwrap().end > last.end);
    }

    #[test]
    fn big_withdrawals_empty_the_portfolio() {
        let heavy = Plan {
            monthly: 0.0,
            yearly_withdrawal: 6_000.0,
            rate: 3.0,
            ..plan()
        };
        let found = project(27_000.0, &heavy, today());
        let year = found.main.exhausted.unwrap();
        assert!((2030..=2033).contains(&year), "{year}");
        assert_eq!(found.main.years.last().unwrap().end, 0.0);
        assert!(found.covered_from.is_none());
        // Never more taken out than there was.
        let taken: f64 = found.main.years.iter().map(|year| year.withdrawn).sum();
        let gains: f64 = found.main.years.iter().map(|year| year.gains).sum();
        assert!((taken - (27_000.0 + gains)).abs() < 0.01);
    }

    #[test]
    fn the_current_year_is_partial_and_paid_net_adds_up() {
        let found = simulate(
            1_000.0,
            &Plan {
                horizon: 2027,
                ..plan()
            },
            0.0,
            true,
            "2026-10-10".parse().unwrap(),
        );
        assert_eq!(found.years[0].year, 2026);
        assert_eq!(found.years[0].months, 2);
        assert_eq!(found.years[1].months, 12);
        let last = found.years.last().unwrap();
        assert!(
            (last.paid_net - last.end).abs() < 1e-6,
            "at 0 %, the value is what was paid in"
        );
    }

    #[test]
    fn refuses_what_cannot_be() {
        assert!(check_plan(&plan(), today()).is_ok());
        assert!(check_plan(
            &Plan {
                horizon: 2026,
                ..plan()
            },
            today()
        )
        .is_err());
        assert!(check_plan(
            &Plan {
                rate: 50.0,
                ..plan()
            },
            today()
        )
        .is_err());
        assert!(check_plan(
            &Plan {
                monthly: -1.0,
                ..plan()
            },
            today()
        )
        .is_err());
        assert!(check_plan(
            &Plan {
                objective: Some(f64::NAN),
                ..plan()
            },
            today()
        )
        .is_err());
    }
}
