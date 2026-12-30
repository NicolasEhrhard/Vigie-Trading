//! What a contract of life insurance is worth between two statements (PLAN-14 § 3 and D6).
//!
//! The statement is the reference. A price of the market takes over only when it agrees with the
//! statement on the day of the statement; nothing is estimated for the rest.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::domain::perf::PeriodGain;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    /// Money of the person that enters.
    Deposit,
    /// From one support to another.
    Switch,
    /// Taken by the insurer, in units.
    Fee,
}

impl OpKind {
    pub fn as_str(self) -> &'static str {
        match self {
            OpKind::Deposit => "DEPOSIT",
            OpKind::Switch => "SWITCH",
            OpKind::Fee => "FEE",
        }
    }

    pub fn of(text: &str) -> Option<Self> {
        [OpKind::Deposit, OpKind::Switch, OpKind::Fee]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// What an operation moved on one support.
#[derive(Debug, Clone, PartialEq)]
pub struct Movement {
    pub name: String,
    pub isin: Option<String>,
    pub amount: f64,
    /// Of one unit; `None` with `units` for a fund in euros.
    pub price: Option<f64>,
    pub units: Option<f64>,
    pub day: NaiveDate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub day: NaiveDate,
    pub kind: OpKind,
    /// As the statement words it.
    pub label: String,
    pub gross: f64,
    pub movements: Vec<Movement>,
}

/// What the person has paid into a contract.
pub fn paid(operations: &[Operation]) -> f64 {
    operations
        .iter()
        .filter(|one| one.kind == OpKind::Deposit)
        .map(|one| one.gross)
        .sum()
}

/// What the insurer took each year, the latest first.
pub fn fees(operations: &[Operation]) -> Vec<(i32, f64)> {
    let mut found: BTreeMap<i32, f64> = BTreeMap::new();
    for one in operations.iter().filter(|one| one.kind == OpKind::Fee) {
        *found.entry(one.day.year()).or_default() -= one.gross;
    }
    found.into_iter().rev().collect()
}

/// What a contract was worth a day, and what had been paid into it by then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daily {
    pub day: NaiveDate,
    pub value: f64,
    pub paid: f64,
}

fn support_key<'a>(name: &'a str, isin: &'a Option<String>) -> &'a str {
    isin.as_deref().unwrap_or(name)
}

/// The value of a contract day by day since its first operation (PLAN-15 § 2 and D7): the units
/// held times the close of the day, plus the funds in euros. Without a close that agrees with the
/// operations, the last price an operation or a statement gave; no interest is estimated.
pub fn curve(
    operations: &[Operation],
    statements: &[(NaiveDate, &[Line])],
    closes: &HashMap<String, BTreeMap<NaiveDate, f64>>,
) -> Vec<Daily> {
    let Some(first) = operations.first().map(|one| one.day) else {
        return Vec::new();
    };
    // The prices the insurer gave, and the supports whose closes say the same.
    let mut given: HashMap<&str, BTreeMap<NaiveDate, f64>> = HashMap::new();
    let mut trusted: BTreeSet<&str> = BTreeSet::new();
    let mut days: BTreeSet<NaiveDate> = BTreeSet::new();
    for movement in operations.iter().flat_map(|one| &one.movements) {
        days.insert(movement.day);
        let (Some(price), Some(units)) = (movement.price, movement.units) else {
            continue;
        };
        let key = support_key(&movement.name, &movement.isin);
        given.entry(key).or_default().insert(movement.day, price);
        let units = Units {
            count: units,
            price,
            day: movement.day,
        };
        if closes.get(key).is_some_and(|found| agrees(&units, found)) {
            trusted.insert(key);
        }
    }
    for (day, lines) in statements {
        days.insert(*day);
        for line in *lines {
            if let Some(units) = line.units {
                let key = support_key(&line.name, &line.isin);
                given.entry(key).or_default().insert(units.day, units.price);
            }
        }
    }
    for key in &trusted {
        if let Some(found) = closes.get(*key) {
            days.extend(found.range(first..).map(|(day, _)| *day));
        }
    }
    days.extend(operations.iter().map(|one| one.day));

    let mut units: BTreeMap<&str, f64> = BTreeMap::new();
    let mut euros: BTreeMap<&str, f64> = BTreeMap::new();
    let mut spent = 0.0;
    let mut next = 0;
    let mut found = Vec::new();
    for day in days.range(first..) {
        while let Some(operation) = operations.get(next).filter(|one| one.day <= *day) {
            if operation.kind == OpKind::Deposit {
                spent += operation.gross;
            }
            for movement in &operation.movements {
                let key = support_key(&movement.name, &movement.isin);
                match movement.units {
                    Some(count) => *units.entry(key).or_default() += count,
                    None => *euros.entry(key).or_default() += movement.amount,
                }
            }
            next += 1;
        }
        // A statement says what a fund in euros holds, its interest included.
        for (_, lines) in statements.iter().filter(|(on, _)| on == day) {
            for line in lines.iter().filter(|line| line.units.is_none()) {
                if let Some(held) = euros.get_mut(support_key(&line.name, &line.isin)) {
                    *held = line.amount;
                }
            }
        }
        let held: f64 = units
            .iter()
            .filter(|(_, count)| count.abs() > 1e-9)
            .map(|(key, count)| {
                let last = |found: &BTreeMap<NaiveDate, f64>| {
                    found.range(..=*day).next_back().map(|(on, at)| (*on, *at))
                };
                let market = closes
                    .get(*key)
                    .filter(|_| trusted.contains(key))
                    .and_then(last);
                let insurer = given.get(key).and_then(last);
                let price = match (market, insurer) {
                    (Some(market), Some(insurer)) if insurer.0 > market.0 => insurer.1,
                    (Some(market), _) => market.1,
                    (None, insurer) => insurer.map_or(0.0, |found| found.1),
                };
                count * price
            })
            .sum();
        found.push(Daily {
            day: *day,
            value: held + euros.values().sum::<f64>(),
            paid: spent,
        });
    }
    found
}

/// Several contracts as one: each keeps its last figures until its next day.
pub fn together(curves: &[Vec<Daily>]) -> Vec<Daily> {
    let days: BTreeSet<NaiveDate> = curves.iter().flatten().map(|one| one.day).collect();
    days.into_iter()
        .map(|day| {
            let mut sum = Daily {
                day,
                value: 0.0,
                paid: 0.0,
            };
            for curve in curves {
                if let Some(last) = curve.iter().take_while(|one| one.day <= day).last() {
                    sum.value += last.value;
                    sum.paid += last.paid;
                }
            }
            sum
        })
        .collect()
}

/// The gains of the periods the cash brokers show, what was paid in left out. `value` is what the
/// contracts are worth now.
pub fn periods(daily: &[Daily], today: NaiveDate, value: f64) -> Vec<PeriodGain> {
    let Some(end) = daily.last() else {
        return Vec::new();
    };
    let before = |day: NaiveDate| day.pred_opt().unwrap_or(day);
    let monday = today - Days::new(u64::from(today.weekday().num_days_from_monday()));
    let bounds = [
        ("Aujourd'hui", Some(before(today)), false),
        ("Cette semaine", Some(before(monday)), false),
        ("Ce mois-ci", today.with_day(1).map(before), false),
        (
            "Depuis le 1er janvier",
            NaiveDate::from_ymd_opt(today.year(), 1, 1).map(before),
            true,
        ),
        ("Sur 1 an", today.checked_sub_months(Months::new(12)), true),
        ("Depuis l'origine", None, true),
    ];
    bounds
        .into_iter()
        .map(|(label, limit, long)| {
            let start =
                limit.and_then(|limit| daily.iter().take_while(|one| one.day <= limit).last());
            let (from, held, paid) =
                start.map_or((None, 0.0, 0.0), |one| (Some(one.day), one.value, one.paid));
            let gain = value - held - (end.paid - paid);
            let base = match from.filter(|_| !long) {
                // The money paid in since counts for the days it was there.
                Some(from) => {
                    let span = (today - from).num_days().max(1) as f64;
                    let mut known = paid;
                    let mut base = held;
                    for one in daily.iter().filter(|one| one.day > from) {
                        let there = (today - one.day).num_days().max(0) as f64 / span;
                        base += (one.paid - known) * there;
                        known = one.paid;
                    }
                    base
                }
                None => value - gain,
            };
            PeriodGain {
                label,
                gain,
                pct: (base > 1e-9).then(|| gain / base * 100.0),
            }
        })
        .collect()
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
    fn the_periods_leave_out_what_was_paid_in() {
        let at = |text: &str, value: f64, paid: f64| Daily {
            day: day(text),
            value,
            paid,
        };
        let one = vec![
            at("2026-11-30", 1000.0, 900.0),
            at("2026-12-29", 1600.0, 1400.0),
            at("2026-12-30", 1616.0, 1400.0),
        ];
        let found = periods(&one, day("2026-12-30"), 1616.0);
        let gain = |label: &str| found.iter().find(|one| one.label == label).unwrap().clone();
        assert!((gain("Aujourd'hui").gain - 16.0).abs() < 1e-9);
        assert!((gain("Aujourd'hui").pct.unwrap() - 1.0).abs() < 1e-9);
        // 616 more, 500 of them paid in.
        assert!((gain("Ce mois-ci").gain - 116.0).abs() < 1e-9);
        assert!((gain("Depuis l'origine").gain - 216.0).abs() < 1e-9);
        // The market is closed: nothing moved today.
        assert_eq!(periods(&one, day("2026-12-31"), 1616.0)[0].gain, 0.0);

        let two = together(&[one, vec![at("2026-12-29", 100.0, 100.0)]]);
        assert_eq!(two[0].value, 1000.0);
        assert_eq!((two[2].value, two[2].paid), (1716.0, 1500.0));
        assert!(periods(&[], day("2026-12-30"), 0.0).is_empty());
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

    fn operation(on: &str, kind: OpKind, gross: f64, moves: &[(&str, f64, f64)]) -> Operation {
        let movements = moves
            .iter()
            .map(|(name, amount, price)| Movement {
                name: (*name).into(),
                isin: None,
                amount: *amount,
                price: (*price > 0.0).then_some(*price),
                units: (*price > 0.0).then(|| amount / price),
                day: day(on),
            })
            .collect();
        Operation {
            day: day(on),
            kind,
            label: "Opération".into(),
            gross,
            movements,
        }
    }

    fn life() -> Vec<Operation> {
        vec![
            operation(
                "2025-03-02",
                OpKind::Deposit,
                1000.0,
                &[("euros", 1000.0, 0.0)],
            ),
            operation(
                "2025-04-02",
                OpKind::Switch,
                1000.0,
                &[("euros", -1000.0, 0.0), ("fonds", 1000.0, 100.0)],
            ),
            operation(
                "2026-06-01",
                OpKind::Deposit,
                220.0,
                &[("fonds", 220.0, 110.0)],
            ),
            operation("2026-06-18", OpKind::Fee, -12.0, &[("fonds", -12.0, 120.0)]),
        ]
    }

    #[test]
    fn the_payments_and_the_fees_are_counted() {
        assert_eq!(paid(&life()), 1220.0);
        assert_eq!(fees(&life()), [(2026, 12.0)]);
    }

    #[test]
    fn the_curve_follows_the_units_held_and_the_prices_known() {
        let none = HashMap::new();
        let found = curve(&life(), &[], &none);
        let values: Vec<(f64, f64)> = found.iter().map(|one| (one.value, one.paid)).collect();
        // Without a close: the price of the last operation.
        assert_eq!(
            values,
            [
                (1000.0, 1000.0),
                (1000.0, 1000.0),
                (1320.0, 1220.0),
                (11.9 * 120.0, 1220.0)
            ]
        );
        // With closes that agree on a day of an operation, the closes.
        let closes = BTreeMap::from([(day("2025-04-02"), 100.0), (day("2026-07-01"), 130.0)]);
        let found = curve(&life(), &[], &HashMap::from([("fonds".into(), closes)]));
        assert_eq!(found.last().unwrap().value, 11.9 * 130.0);
        // Those of another share are left out.
        let closes = BTreeMap::from([(day("2025-04-02"), 50.0), (day("2026-07-01"), 65.0)]);
        let found = curve(&life(), &[], &HashMap::from([("fonds".into(), closes)]));
        assert_eq!(found.last().unwrap().value, 11.9 * 120.0);
    }

    #[test]
    fn a_contract_turns_eight() {
        assert_eq!(eight_years(day("2021-05-14")), Some(day("2029-05-14")));
        // Born on a 29 February, eight years later that day exists again.
        assert_eq!(eight_years(day("2024-02-29")), Some(day("2032-02-29")));
    }
}
