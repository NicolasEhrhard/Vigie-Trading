//! Compound growth with monthly payments (PLAN-6 § 5.1 and § 5.2). Hypotheses only: nothing
//! here is a forecast. Rates are yearly, in percent; payments are made at the end of each month.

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

/// The value at the end of each month, `months + 1` points from `start`.
pub fn path(start: f64, yearly_pct: f64, monthly: f64, months: u32) -> Vec<f64> {
    let m = monthly_rate(yearly_pct);
    let mut value = start;
    let mut points = Vec::with_capacity(months as usize + 1);
    points.push(value);
    for _ in 0..months {
        value = value * (1.0 + m) + monthly;
        points.push(value);
    }
    points
}

/// The monthly payment that reaches `target` after `months`; 0 when `start` alone does.
pub fn needed_monthly(start: f64, yearly_pct: f64, months: u32, target: f64) -> Option<f64> {
    if months == 0 {
        return (start >= target).then_some(0.0);
    }
    let m = monthly_rate(yearly_pct);
    let n = f64::from(months);
    let (factor, annuity) = if m.abs() < 1e-12 {
        (1.0, n)
    } else {
        let factor = (1.0 + m).powf(n);
        (factor, (factor - 1.0) / m)
    };
    Some(((target - start * factor) / annuity).max(0.0))
}

/// The first month whose value reaches `target`, at most `limit` months ahead.
pub fn reach_month(
    start: f64,
    yearly_pct: f64,
    monthly: f64,
    target: f64,
    limit: u32,
) -> Option<u32> {
    if start >= target {
        return Some(0);
    }
    let m = monthly_rate(yearly_pct);
    let mut value = start;
    for month in 1..=limit {
        value = value * (1.0 + m) + monthly;
        if value >= target {
            return Some(month);
        }
    }
    None
}

/// A value of `months` ahead, in euros of today.
pub fn deflate(value: f64, inflation_pct: f64, months: u32) -> f64 {
    value / (1.0 + inflation_pct / 100.0).powf(f64::from(months) / 12.0)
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
    fn a_goal_under_three_hypotheses() {
        // PLAN-6 § 5.2.
        for (rate, value) in [(2.0, 64_158.93), (5.0, 78_886.84), (8.0, 97_215.78)] {
            let found = grow(20_000.0, rate, 300.0, 120);
            assert!(near(found, value), "{rate}: {found}");
            let walked = path(20_000.0, rate, 300.0, 120);
            assert!(near(walked[120], value));
        }
        assert!(near(deflate(78_886.84, 2.0, 120), 64_714.69));
        assert!(near(
            needed_monthly(20_000.0, 5.0, 120, 100_000.0).unwrap(),
            436.78
        ));
    }

    #[test]
    fn zero_rate_reached_goal_and_reach_date() {
        assert!(near(grow(1_000.0, 0.0, 100.0, 12), 2_200.0));
        assert_eq!(needed_monthly(200_000.0, 5.0, 120, 100_000.0), Some(0.0));
        assert_eq!(reach_month(100.0, 0.0, 10.0, 150.0, 600), Some(5));
        assert_eq!(reach_month(100.0, 0.0, 0.0, 150.0, 600), None);
        assert_eq!(reach_month(200.0, 0.0, 0.0, 150.0, 600), Some(0));
    }

    #[test]
    fn order_fees_grow_like_payments() {
        assert!(near(yearly_outflow_cost(12.0, 0.0, 30), 360.0));
        assert!(yearly_outflow_cost(12.0, 5.0, 30) > 360.0);
    }
}
