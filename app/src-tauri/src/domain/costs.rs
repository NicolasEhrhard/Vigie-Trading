//! What the portfolio really costs (PLAN-4 § 5.8): order fees, yearly fees of the funds, taxes
//! withheld and left to pay, and what selling now would lose between the two prices.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde::Serialize;

use crate::domain::bilan::paris_day;
use crate::domain::perf::{end_of_day, Holding};
use crate::domain::positions::position;

/// The fee and the withheld tax of one operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Charge {
    pub ts: i64,
    pub fee: f64,
    /// Tax withheld on a dividend or an interest.
    pub withheld: f64,
}

/// A fund held now or before.
#[derive(Debug, Clone, Default)]
pub struct Fund {
    /// Yearly costs, in percent, when Trade Republic gives them.
    pub ter: Option<f64>,
    /// One per account.
    pub holdings: Vec<Holding>,
    /// Value held now.
    pub value: f64,
}

/// The costs of a calendar year, or since the first operation.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub orders: f64,
    pub fund_fees: f64,
    /// Funds held in the period whose yearly fees are not known.
    pub unknown_funds: usize,
    pub withheld: f64,
    /// « Impôt restant estimé » of the tax view; absent for a year to come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_tax: Option<f64>,
    /// What selling now would lose; absent for a past year or without a selling price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<f64>,
    pub total: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Costs {
    pub year: Column,
    pub all: Column,
    /// Total ÷ (gains + total) since the first operation; absent without a gain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_pct: Option<f64>,
    /// Yearly fees of the funds at their values of now; absent when none is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yearly_fund_fees: Option<f64>,
}

pub struct Input<'a> {
    /// The year shown.
    pub year: i32,
    pub today: NaiveDate,
    pub charges: &'a [Charge],
    pub funds: &'a [Fund],
    /// Tax left to pay of each calendar year up to this one.
    pub taxes: &'a BTreeMap<i32, f64>,
    /// What selling every line now would lose, when a selling price is known.
    pub exit: Option<f64>,
    /// Gain since the first operation.
    pub gain: f64,
}

/// For each calendar year the fund was held: the sum over each day held of
/// `value × TER / 365`, with the quantity held and the last close of that day.
fn fees_by_year(fund: &Fund, today: NaiveDate) -> BTreeMap<i32, f64> {
    let rate = fund.ter.unwrap_or(0.0) / 100.0 / 365.0;
    let mut years = BTreeMap::new();
    for holding in &fund.holdings {
        let movements = &holding.movements;
        let Some(first) = movements.first().and_then(|first| paris_day(first.ts)) else {
            continue;
        };
        let (mut next, mut qty) = (0, 0.0);
        for day in first.iter_days().take_while(|day| *day <= today) {
            let end = end_of_day(day);
            let before = next;
            while next < movements.len() && movements[next].ts <= end {
                next += 1;
            }
            if next != before {
                qty = position(&movements[..next]).qty;
            }
            if qty > 0.0 {
                let close = holding.closes.range(..=day).next_back();
                let value = close.map_or(0.0, |(_, close)| qty * close);
                *years.entry(day.year()).or_insert(0.0) += value * rate;
            }
        }
    }
    years
}

pub fn measure(input: Input) -> Costs {
    let funds: Vec<(&Fund, BTreeMap<i32, f64>)> = input
        .funds
        .iter()
        .map(|fund| (fund, fees_by_year(fund, input.today)))
        .collect();
    // `None` for every year since the first operation.
    let column = |year: Option<i32>| {
        let kept = |found: i32| year.is_none_or(|year| year == found);
        let charges = input.charges.iter().filter(|charge| {
            year.is_none() || paris_day(charge.ts).is_some_and(|day| kept(day.year()))
        });
        let (orders, withheld) = charges.fold((0.0, 0.0), |(orders, withheld), charge| {
            (orders + charge.fee, withheld + charge.withheld)
        });
        let mut fund_fees = 0.0;
        let mut unknown_funds = 0;
        for (fund, years) in &funds {
            let mut held = years.iter().filter(|(found, _)| kept(**found)).peekable();
            if fund.ter.is_none() && held.peek().is_some() {
                unknown_funds += 1;
            }
            fund_fees += held.map(|(_, fees)| fees).sum::<f64>();
        }
        let this_year = input.today.year();
        let estimated_tax = match year {
            Some(year) => {
                (year <= this_year).then(|| input.taxes.get(&year).copied().unwrap_or(0.0))
            }
            None => Some(input.taxes.values().sum()),
        };
        // What selling now would cost belongs to the current year.
        let exit = input.exit.filter(|_| kept(this_year));
        Column {
            orders,
            fund_fees,
            unknown_funds,
            withheld,
            estimated_tax,
            exit,
            total: orders
                + fund_fees
                + withheld
                + estimated_tax.unwrap_or(0.0)
                + exit.unwrap_or(0.0),
        }
    };
    let (year, all) = (column(Some(input.year)), column(None));
    let known: Vec<f64> = input
        .funds
        .iter()
        .filter(|fund| fund.value > 0.0)
        .filter_map(|fund| Some(fund.value * fund.ter? / 100.0))
        .collect();
    Costs {
        share_pct: (input.gain > 0.0).then(|| all.total / (input.gain + all.total) * 100.0),
        yearly_fund_fees: (!known.is_empty()).then(|| known.iter().sum()),
        year,
        all,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::classify::Kind;
    use crate::domain::positions::Movement;

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    fn noon(date: NaiveDate) -> i64 {
        end_of_day(date) - 43_200
    }

    fn movement(date: NaiveDate, kind: Kind, shares: f64) -> Movement {
        Movement {
            ts: noon(date),
            kind,
            shares,
            amount: shares * 100.0,
        }
    }

    /// A fund whose share is always worth 100.
    fn fund(ter: Option<f64>, movements: Vec<Movement>) -> Fund {
        Fund {
            ter,
            holdings: vec![Holding {
                movements,
                closes: BTreeMap::from([(day(2024, 1, 1), 100.0)]),
                spread: 0.0,
            }],
            value: 0.0,
        }
    }

    fn input<'a>(year: i32, funds: &'a [Fund], taxes: &'a BTreeMap<i32, f64>) -> Input<'a> {
        Input {
            year,
            today: day(2026, 3, 10),
            charges: &[],
            funds,
            taxes,
            exit: None,
            gain: 0.0,
        }
    }

    /// What 10 000 held `days` days cost at 0.2 % a year.
    fn costs_of(days: u32) -> f64 {
        10_000.0 * 0.002 * f64::from(days) / 365.0
    }

    #[test]
    fn counts_the_yearly_fees_of_a_fund_held_half_the_year() {
        let funds = [fund(
            Some(0.2),
            vec![
                movement(day(2025, 1, 1), Kind::Buy, 100.0),
                movement(day(2025, 7, 1), Kind::Sell, 100.0),
            ],
        )];
        let taxes = BTreeMap::new();
        let costs = measure(input(2025, &funds, &taxes));
        // From January 1st to June 30th.
        assert!(near(costs.year.fund_fees, costs_of(181)), "{costs:?}");
        assert!(near(costs.all.fund_fees, costs_of(181)));
        assert!(near(
            measure(input(2026, &funds, &taxes)).year.fund_fees,
            0.0
        ));
    }

    #[test]
    fn follows_the_quantity_of_each_day_through_purchases_and_sales() {
        let funds = [fund(
            Some(0.2),
            vec![
                movement(day(2024, 12, 22), Kind::Buy, 100.0),
                // Twice as much from January 11th, nothing from January 21st.
                movement(day(2025, 1, 11), Kind::Buy, 100.0),
                movement(day(2025, 1, 21), Kind::Sell, 200.0),
            ],
        )];
        let taxes = BTreeMap::new();
        let before = measure(input(2024, &funds, &taxes));
        assert!(near(before.year.fund_fees, costs_of(10)), "{before:?}");
        let after = measure(input(2025, &funds, &taxes));
        assert!(near(
            after.year.fund_fees,
            costs_of(10) + 2.0 * costs_of(10)
        ));
        assert!(near(after.all.fund_fees, costs_of(40)));
    }

    #[test]
    fn says_which_funds_have_no_known_fees() {
        let mut held = fund(None, vec![movement(day(2025, 6, 1), Kind::Buy, 10.0)]);
        held.value = 1000.0;
        let funds = [held];
        let taxes = BTreeMap::new();
        let costs = measure(input(2025, &funds, &taxes));
        assert_eq!((costs.year.unknown_funds, costs.all.unknown_funds), (1, 1));
        assert!(near(costs.all.fund_fees, 0.0));
        assert_eq!(costs.yearly_fund_fees, None);
        // Not held yet that year.
        assert_eq!(measure(input(2024, &funds, &taxes)).year.unknown_funds, 0);
        let mut other = fund(Some(0.5), vec![movement(day(2025, 6, 1), Kind::Buy, 10.0)]);
        other.value = 2000.0;
        let funds = [funds[0].clone(), other];
        let costs = measure(input(2025, &funds, &taxes));
        assert!(near(costs.yearly_fund_fees.unwrap(), 10.0));
        assert_eq!(costs.year.unknown_funds, 1);
    }

    #[test]
    fn adds_up_each_year_and_takes_the_share_of_the_gains() {
        let charge = |date, fee, withheld| Charge {
            ts: noon(date),
            fee,
            withheld,
        };
        let charges = [
            charge(day(2025, 3, 1), 1.0, 0.0),
            charge(day(2025, 5, 1), 0.0, 4.0),
            charge(day(2026, 2, 1), 2.0, 0.0),
        ];
        let taxes = BTreeMap::from([(2025, 30.0), (2026, 5.0)]);
        let shown = |year| {
            measure(Input {
                charges: &charges,
                exit: Some(3.0),
                gain: 955.0,
                ..input(year, &[], &taxes)
            })
        };
        let past = shown(2025);
        assert!(near(past.year.orders, 1.0) && near(past.year.withheld, 4.0));
        assert_eq!(past.year.estimated_tax, Some(30.0));
        assert_eq!(past.year.exit, None);
        assert!(near(past.year.total, 35.0), "{past:?}");
        // 3 of fees, 4 withheld, 35 left to pay, 3 to sell.
        assert!(near(past.all.total, 45.0), "{past:?}");
        assert!(near(past.share_pct.unwrap(), 4.5), "{past:?}");
        let current = shown(2026);
        assert_eq!(current.year.exit, Some(3.0));
        assert!(near(current.year.total, 10.0), "{current:?}");
        let to_come = shown(2027);
        assert_eq!(to_come.year.estimated_tax, None);
        let lost = measure(Input {
            gain: -1.0,
            ..input(2026, &[], &taxes)
        });
        assert_eq!(lost.share_pct, None);
    }
}
