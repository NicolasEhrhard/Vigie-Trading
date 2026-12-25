//! What a contract of life insurance is worth between two statements (PLAN-14 § 3 and D6).
//!
//! The statement is the reference. A price of the market takes over only when it agrees with the
//! statement on the day of the statement; nothing is estimated for the rest.

use std::collections::BTreeMap;

use chrono::{Months, NaiveDate};

/// How far the close of a place may be from the price of the statement on the same day. The file
/// rounds to the cent, and another place may close a little apart.
const SAME_PRICE: f64 = 0.01;
/// The age from which a contract is taxed less.
const YEARS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Fund,
    RealEstate,
    /// Capital in euros: no unit to follow.
    Euro,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Fund => "FUND",
            Kind::RealEstate => "REAL_ESTATE",
            Kind::Euro => "EURO",
        }
    }

    pub fn of(text: &str) -> Option<Self> {
        [Kind::Fund, Kind::RealEstate, Kind::Euro]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// The units of a line, with the price the statement gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Units {
    pub count: f64,
    pub price: f64,
    pub day: NaiveDate,
}

/// A line of a statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub name: String,
    pub isin: Option<String>,
    pub kind: Kind,
    /// `None` for a line that is only an amount.
    pub units: Option<Units>,
    pub amount: f64,
    /// The average price paid for one unit.
    pub cost: Option<f64>,
}

/// What a line is worth now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Worth {
    pub value: f64,
    /// The price of one unit and its day.
    pub price: Option<(f64, NaiveDate)>,
    /// The price is one of the market, not that of the statement.
    pub from_market: bool,
    /// `(gain, what was paid)`, when the price paid is known.
    pub gain: Option<(f64, f64)>,
}

/// Whether closes are those of the fund: on the day of the statement they say its price.
pub fn agrees(units: &Units, closes: &BTreeMap<NaiveDate, f64>) -> bool {
    closes
        .get(&units.day)
        .is_some_and(|close| (close / units.price - 1.0).abs() <= SAME_PRICE)
}

pub fn worth(line: &Line, closes: &BTreeMap<NaiveDate, f64>) -> Worth {
    let Some(units) = line.units else {
        return Worth {
            value: line.amount,
            price: None,
            from_market: false,
            gain: None,
        };
    };
    let later = closes
        .iter()
        .next_back()
        .map(|(day, close)| (*close, *day))
        .filter(|(_, day)| *day > units.day && agrees(&units, closes));
    let price = later.unwrap_or((units.price, units.day));
    Worth {
        value: later.map_or(line.amount, |(close, _)| units.count * close),
        price: Some(price),
        from_market: later.is_some(),
        gain: line
            .cost
            .map(|cost| (units.count * (price.0 - cost), units.count * cost)),
    }
}

/// The sum of the gains known and of what was paid for them; `None` when no line has one.
pub fn gain<'a>(lines: impl IntoIterator<Item = &'a Worth>) -> Option<(f64, f64)> {
    lines
        .into_iter()
        .filter_map(|worth| worth.gain)
        .reduce(|(gain, paid), (more, cost)| (gain + more, paid + cost))
}

/// The day a contract turns eight.
pub fn eight_years(opened_on: NaiveDate) -> Option<NaiveDate> {
    opened_on.checked_add_months(Months::new(12 * YEARS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn line(units: Option<Units>, amount: f64, cost: Option<f64>) -> Line {
        Line {
            name: "Fonds inventé".into(),
            isin: None,
            kind: Kind::Fund,
            units,
            amount,
            cost,
        }
    }

    const fn units(day: NaiveDate) -> Option<Units> {
        Some(Units {
            count: 10.0,
            price: 100.0,
            day,
        })
    }

    #[test]
    fn a_price_that_agrees_with_the_statement_takes_over() {
        let line = line(units(day("2026-12-18")), 1000.0, Some(80.0));
        let closes = BTreeMap::from([(day("2026-12-18"), 100.4), (day("2026-12-23"), 110.0)]);
        let now = worth(&line, &closes);
        assert_eq!(now.value, 1100.0);
        assert_eq!(now.price, Some((110.0, day("2026-12-23"))));
        assert!(now.from_market);
        assert_eq!(now.gain, Some((300.0, 800.0)));
    }

    #[test]
    fn without_a_price_that_agrees_the_statement_stays() {
        let line = line(units(day("2026-12-18")), 1000.0, Some(80.0));
        for closes in [
            // No price at all.
            BTreeMap::new(),
            // Those of another share: far from the statement on its day.
            BTreeMap::from([(day("2026-12-18"), 55.0), (day("2026-12-23"), 60.0)]),
            // Nothing says what the place quoted that day.
            BTreeMap::from([(day("2026-12-17"), 100.0), (day("2026-12-23"), 110.0)]),
            // Nothing later than the statement.
            BTreeMap::from([(day("2026-12-18"), 100.0)]),
        ] {
            let now = worth(&line, &closes);
            assert_eq!(now.value, 1000.0);
            assert_eq!(now.price, Some((100.0, day("2026-12-18"))));
            assert!(!now.from_market);
            assert_eq!(now.gain, Some((200.0, 800.0)));
        }
    }

    #[test]
    fn the_gain_only_counts_the_lines_with_a_price_paid() {
        let none = BTreeMap::new();
        let fund = worth(&line(units(day("2026-12-18")), 1000.0, Some(80.0)), &none);
        let euros = worth(&line(None, 6000.0, None), &none);
        let unknown = worth(&line(units(day("2026-12-18")), 1000.0, None), &none);
        assert_eq!(euros.value, 6000.0);
        assert_eq!(gain([&fund, &euros, &unknown]), Some((200.0, 800.0)));
        assert_eq!(gain([&euros]), None);
    }

    #[test]
    fn a_contract_turns_eight() {
        assert_eq!(eight_years(day("2021-05-14")), Some(day("2029-05-14")));
        // Born on a 29 February, eight years later that day exists again.
        assert_eq!(eight_years(day("2024-02-29")), Some(day("2032-02-29")));
    }
}
