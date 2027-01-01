//! What a bank account says of the spending (PLAN-19 § 3): which operations are one, which are
//! money put aside or moved between accounts, and how a month compares with the three before.
//!
//! The money of the brokers is only read here to leave it out of the spending; nothing of the bank
//! goes the other way (D2).

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Months, NaiveDate};

use crate::db::bank::Operation;

/// Days between the two sides of a transfer, at most.
const ASIDE_DAYS: i64 = 5;
const INNER_DAYS: i64 = 3;
/// Between two accounts of brokers, the money is there at once.
const BROKERS_SECS: i64 = 600;
const SAME: f64 = 0.005;
/// What a month is compared with.
const BEFORE: u32 = 3;

pub const UNSORTED: &str = "À classer";
/// Categories of the bank that say the money only moved.
const MOVED: [&str; 5] = [
    "mouvements internes",
    "comptes à comptes",
    "épargne",
    "epargne",
    "placement",
];

/// Where the money of a broker comes from, as far as it says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// From one account of the brokers to another: it never went through a bank.
    Inner,
    Bourso,
    OtherBank,
    Unknown,
}

/// What a broker received (positive) or gave back (negative).
#[derive(Clone, Debug, PartialEq)]
pub struct Movement {
    /// Unix seconds.
    pub ts: i64,
    pub amount: f64,
    /// The connection of the broker.
    pub broker: String,
    pub origin: Origin,
}

/// The bank of an IBAN: in France, the five digits after the key.
pub fn origin_of(iban: &str) -> Origin {
    let iban: String = iban.split_whitespace().collect();
    if iban.is_empty() {
        Origin::Unknown
    } else if iban.starts_with("FR") && iban.get(4..9) == Some("40618") {
        Origin::Bourso
    } else {
        Origin::OtherBank
    }
}

/// Marks the money that went from one account of the brokers to another.
pub fn mark_inner(movements: &mut [Movement]) {
    for out in 0..movements.len() {
        let (ts, amount) = (movements[out].ts, movements[out].amount);
        if amount >= 0.0 {
            continue;
        }
        let into = movements
            .iter()
            .enumerate()
            .filter(|(_, one)| {
                !matches!(one.origin, Origin::Inner | Origin::Bourso)
                    && (one.amount + amount).abs() < SAME
                    && (one.ts - ts).abs() <= BROKERS_SECS
            })
            .min_by_key(|(_, one)| (one.ts - ts).abs())
            .map(|(index, _)| index);
        if let Some(into) = into {
            movements[into].origin = Origin::Inner;
            movements[out].origin = Origin::Inner;
        }
    }
}

/// What an operation is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    In,
    /// A spending, and its category.
    Spent(String),
    /// Found at a broker.
    Aside,
    /// Found on another account of the bank.
    Inner,
    /// Not a spending: the person said so, or the bank does.
    Left,
}

/// The part of a label that stays from one operation of a merchant to the next.
pub fn merchant(label: &str) -> String {
    let label = label.to_uppercase();
    let words: Vec<&str> = label
        .split_whitespace()
        .filter(|word| !word.chars().any(|c| c.is_ascii_digit()))
        .collect();
    if words.is_empty() {
        label.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        words.join(" ")
    }
}

fn out(operation: &Operation) -> bool {
    !operation.pending && operation.amount < 0.0
}

/// The operations a broker received: same amount, five days apart at most, the nearest first. What
/// cannot come from this bank is left out. When two brokers fit, the money was put aside anyway.
fn put_aside<'a>(
    operations: impl Iterator<Item = &'a Operation>,
    movements: &[Movement],
) -> BTreeSet<&'a str> {
    let mut taken = BTreeSet::new();
    let mut found = BTreeSet::new();
    for operation in operations.filter(|one| out(one)) {
        let nearest = movements
            .iter()
            .enumerate()
            .filter(|(index, one)| {
                !taken.contains(index)
                    && matches!(one.origin, Origin::Bourso | Origin::Unknown)
                    && (one.amount + operation.amount).abs() < SAME
            })
            .filter_map(|(index, one)| {
                let day = chrono::DateTime::from_timestamp(one.ts, 0)?
                    .with_timezone(&chrono_tz::Europe::Paris)
                    .date_naive();
                Some(((day - operation.day).num_days().abs(), index))
            })
            .filter(|(days, _)| *days <= ASIDE_DAYS)
            .min();
        if let Some((_, index)) = nearest {
            taken.insert(index);
            found.insert(operation.id.as_str());
        }
    }
    found
}

/// The operations of `account` that arrived on another account of the bank.
fn moved_inside(accounts: &[Vec<Operation>], account: usize) -> BTreeSet<&str> {
    let mut taken = BTreeSet::new();
    let mut found = BTreeSet::new();
    for operation in accounts[account].iter().filter(|one| out(one)) {
        let other = accounts
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != account)
            .flat_map(|(index, list)| list.iter().map(move |one| (index, one)))
            .filter(|(index, one)| {
                !one.pending
                    && (one.amount + operation.amount).abs() < SAME
                    && !taken.contains(&(*index, one.id.as_str()))
            })
            .map(|(index, one)| {
                let days = (one.day - operation.day).num_days().abs();
                (days, index, one.id.as_str())
            })
            .filter(|(days, ..)| *days <= INNER_DAYS)
            .min();
        if let Some((_, index, id)) = other {
            taken.insert((index, id));
            found.insert(operation.id.as_str());
        }
    }
    found
}

/// What each operation of each account is. `chosen`: the category of a merchant, `None` when it is
/// not a spending; the choice of the person comes before everything.
pub fn classify(
    accounts: &[Vec<Operation>],
    movements: &[Movement],
    chosen: &BTreeMap<String, Option<String>>,
) -> Vec<Vec<Kind>> {
    accounts
        .iter()
        .enumerate()
        .map(|(index, operations)| {
            let inside = moved_inside(accounts, index);
            let aside = put_aside(
                operations
                    .iter()
                    .filter(|one| !inside.contains(one.id.as_str())),
                movements,
            );
            operations
                .iter()
                .map(|one| {
                    if one.amount >= 0.0 {
                        return Kind::In;
                    }
                    if let Some(choice) = chosen.get(&merchant(&one.label)) {
                        return choice.clone().map_or(Kind::Left, Kind::Spent);
                    }
                    if inside.contains(one.id.as_str()) {
                        return Kind::Inner;
                    }
                    if aside.contains(one.id.as_str()) {
                        return Kind::Aside;
                    }
                    let Some(category) = one.category.as_deref() else {
                        return Kind::Spent(UNSORTED.into());
                    };
                    let name = category.to_lowercase();
                    if MOVED.iter().any(|word| name.contains(word)) {
                        Kind::Left
                    } else if name.starts_with("non cat") {
                        Kind::Spent(UNSORTED.into())
                    } else {
                        Kind::Spent(category.to_owned())
                    }
                })
                .collect()
        })
        .collect()
}

/// A booked spending, its amount positive.
#[derive(Clone, Debug, PartialEq)]
pub struct Spending {
    pub day: NaiveDate,
    pub amount: f64,
    pub category: String,
}

/// A category over a month.
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub category: String,
    pub amount: f64,
    /// What it usually is by the same day.
    pub usual: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Month {
    /// The last day counted: the one of the reading, or the end of the month.
    pub until: u32,
    pub total: f64,
    /// The mean of the three months before by the same day; absent when one is not known whole.
    pub usual: Option<f64>,
    /// By the end of each day, from the first.
    pub curve: Vec<f64>,
    /// The same, over the whole month.
    pub usual_curve: Vec<f64>,
    /// The largest first.
    pub shares: Vec<Share>,
}

pub fn month_of(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

fn last_day(month: NaiveDate) -> u32 {
    (month + Months::new(1))
        .pred_opt()
        .map_or(31, |day| day.day())
}

/// Cents: a sum of amounts is not exact.
fn round(amount: f64) -> f64 {
    (amount * 100.0).round() / 100.0
}

/// A month of spending. `month`: its first day; `since`: the oldest operation known; `read`: the day
/// of the reading.
pub fn month(all: &[Spending], month: NaiveDate, since: NaiveDate, read: NaiveDate) -> Month {
    let days = last_day(month);
    let until = if month == month_of(read) {
        read.day()
    } else {
        days
    };
    // By a day of a month; a category alone, or all of them.
    let by = |month: NaiveDate, day: u32, category: Option<&str>| -> f64 {
        all.iter()
            .filter(|one| month_of(one.day) == month && one.day.day() <= day)
            .filter(|one| category.is_none_or(|name| one.category == name))
            .map(|one| one.amount)
            .sum()
    };
    let before: Vec<NaiveDate> = (1..=BEFORE)
        .filter_map(|back| month.checked_sub_months(Months::new(back)))
        .collect();
    let known = before.len() == BEFORE as usize && before.iter().all(|first| *first >= since);
    // A finished month is compared with whole months, however many days they have.
    let usual_by = |day: u32, category: Option<&str>| {
        let day = if day == days { 31 } else { day };
        known.then(|| {
            let sum: f64 = before.iter().map(|one| by(*one, day, category)).sum();
            round(sum / f64::from(BEFORE))
        })
    };
    let names: BTreeSet<&str> = all
        .iter()
        .filter(|one| month_of(one.day) == month || known && before.contains(&month_of(one.day)))
        .map(|one| one.category.as_str())
        .collect();
    let mut shares: Vec<Share> = names
        .into_iter()
        .map(|name| Share {
            category: name.to_owned(),
            amount: round(by(month, until, Some(name))),
            usual: usual_by(until, Some(name)),
        })
        .filter(|share| share.amount > 0.0 || share.usual.is_some_and(|usual| usual > 0.0))
        .collect();
    shares.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    Month {
        until,
        total: round(by(month, until, None)),
        usual: usual_by(until, None),
        curve: (1..=until).map(|day| round(by(month, day, None))).collect(),
        usual_curve: (1..=days).filter_map(|day| usual_by(day, None)).collect(),
        shares,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn operation(id: &str, on: &str, amount: f64, label: &str, category: &str) -> Operation {
        Operation {
            id: id.into(),
            day: day(on),
            amount,
            label: label.into(),
            category: Some(category.to_owned()).filter(|name| !name.is_empty()),
            pending: false,
        }
    }

    fn moved(on: &str, amount: f64, broker: &str, origin: Origin) -> Movement {
        Movement {
            ts: day(on).and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp(),
            amount,
            broker: broker.into(),
            origin,
        }
    }

    fn spent(name: &str) -> Kind {
        Kind::Spent(name.into())
    }

    #[test]
    fn what_a_broker_received_is_not_a_spending() {
        let list = vec![
            operation("1", "2026-09-30", -200.0, "VIR", "Virements émis"),
            operation("2", "2026-10-10", -100.0, "VIR", "Virements émis"),
            operation("3", "2026-10-25", -75.0, "VIR", "Virements émis"),
            operation("4", "2026-11-10", -300.0, "VIR", "Virements émis"),
            operation("5", "2026-11-10", -300.0, "VIR", "Virements émis"),
            operation("6", "2026-11-10", -300.0, "VIR", "Virements émis"),
            operation("7", "2026-12-01", -40.0, "VIR", "Virements émis"),
        ];
        let movements = [
            moved("2026-10-02", 200.0, "tr", Origin::Bourso),
            // Two brokers fit: put aside all the same.
            moved("2026-10-11", 100.0, "xtb", Origin::Unknown),
            moved("2026-10-12", 100.0, "ig", Origin::Unknown),
            // From another bank, or between brokers: never this one.
            moved("2026-10-25", 75.0, "tr", Origin::OtherBank),
            moved("2026-10-25", 75.0, "tr", Origin::Inner),
            // Two deposits cover two transfers, not three.
            moved("2026-11-10", 300.0, "tr", Origin::Bourso),
            moved("2026-11-11", 300.0, "tr", Origin::Bourso),
            // Too far.
            moved("2026-12-07", 40.0, "ig", Origin::Unknown),
        ];
        let kinds = classify(&[list], &movements, &BTreeMap::new());
        let other = || spent("Virements émis");
        assert_eq!(
            kinds[0],
            [
                Kind::Aside,
                Kind::Aside,
                other(),
                Kind::Aside,
                Kind::Aside,
                other(),
                other(),
            ]
        );
    }

    #[test]
    fn the_money_between_brokers_is_told_apart() {
        let mut list = [
            moved("2026-10-02", -150.0, "xtb", Origin::Unknown),
            moved("2026-10-02", 150.0, "tr", Origin::OtherBank),
            moved("2026-10-02", 150.0, "tr", Origin::Bourso),
            moved("2026-10-03", 150.0, "tr", Origin::Unknown),
        ];
        mark_inner(&mut list);
        assert_eq!(
            list.map(|one| one.origin),
            [
                Origin::Inner,
                Origin::Inner,
                Origin::Bourso,
                Origin::Unknown
            ]
        );
        assert_eq!(origin_of("FR76 4061 8000 0000"), Origin::Bourso);
        assert_eq!(origin_of("FR7610278000000"), Origin::OtherBank);
        assert_eq!(origin_of(""), Origin::Unknown);
    }

    #[test]
    fn the_choice_of_the_person_comes_first() {
        let current = vec![
            operation("1", "2026-12-01", -20.0, "CARTE 30/11 CAFÉ", "Restaurants"),
            operation("2", "2026-12-02", -30.0, "CARTE 02/12 Café", "Restaurants"),
            operation("3", "2026-12-03", -50.0, "VIR LIVRET", "Virements émis"),
            operation("4", "2026-12-04", -9.0, "INCONNU", ""),
            operation(
                "5",
                "2026-12-05",
                -8.0,
                "X",
                "Mouvements internes débiteurs",
            ),
            operation("6", "2026-12-05", -7.0, "AMI", "Cadeaux"),
            operation("7", "2026-12-06", 12.0, "REMBOURSEMENT", "Restaurants"),
            operation("8", "2026-12-06", -6.0, "Y", "Non catégorisé"),
        ];
        let book = vec![operation("1", "2026-12-04", 50.0, "VIR", "Virements reçus")];
        let chosen = [
            ("CARTE CAFÉ".to_owned(), Some("Sorties".to_owned())),
            ("AMI".to_owned(), None),
        ]
        .into();
        let kinds = classify(&[current, book], &[], &chosen);
        assert_eq!(
            kinds,
            [
                vec![
                    spent("Sorties"),
                    spent("Sorties"),
                    Kind::Inner,
                    spent(UNSORTED),
                    Kind::Left,
                    Kind::Left,
                    Kind::In,
                    spent(UNSORTED),
                ],
                vec![Kind::In],
            ]
        );
        assert_eq!(merchant("12345 678"), "12345 678");
    }

    fn spending(on: &str, amount: f64, category: &str) -> Spending {
        Spending {
            day: day(on),
            amount,
            category: category.into(),
        }
    }

    #[test]
    fn a_month_is_compared_by_the_same_day() {
        let all = [
            spending("2026-09-05", 30.0, "Courses"),
            spending("2026-09-28", 500.0, "Logement"),
            spending("2026-10-10", 60.0, "Courses"),
            spending("2026-11-01", 90.0, "Courses"),
            spending("2026-11-11", 1000.0, "Achats"),
            spending("2026-12-02", 40.1, "Courses"),
            spending("2026-12-10", 20.2, "Loisirs"),
        ];
        let now = month(
            &all,
            day("2026-12-01"),
            day("2026-09-01"),
            day("2026-12-10"),
        );
        // By hand: 40.10 + 20.20, against (30 + 60 + 90) / 3.
        assert_eq!((now.total, now.usual, now.until), (60.3, Some(60.0), 10));
        assert_eq!(now.curve.len(), 10);
        assert_eq!(
            (now.curve[0], now.curve[1], now.curve[9]),
            (0.0, 40.1, 60.3)
        );
        assert_eq!(now.usual_curve.len(), 31);
        assert_eq!((now.usual_curve[9], now.usual_curve[30]), (60.0, 560.0));
        let shares: Vec<(&str, f64, Option<f64>)> = now
            .shares
            .iter()
            .map(|one| (one.category.as_str(), one.amount, one.usual))
            .collect();
        // What only comes later in the usual month is not missing yet.
        assert_eq!(
            shares,
            [("Courses", 40.1, Some(60.0)), ("Loisirs", 20.2, Some(0.0))]
        );
    }

    #[test]
    fn a_short_month_is_compared_with_whole_ones() {
        let all = [
            spending("2026-08-31", 30.0, "Courses"),
            spending("2026-11-02", 1.0, "Courses"),
        ];
        let past = month(
            &all,
            day("2026-11-01"),
            day("2026-08-01"),
            day("2026-12-10"),
        );
        assert_eq!((past.until, past.usual), (30, Some(10.0)));
        assert_eq!(past.usual_curve.last(), Some(&10.0));
        assert_eq!(past.usual_curve[28], 0.0);
        // A month that is not known whole gives no comparison.
        let past = month(
            &all,
            day("2026-11-01"),
            day("2026-08-02"),
            day("2026-12-10"),
        );
        assert_eq!((past.total, past.usual), (1.0, None));
        assert!(past.usual_curve.is_empty());
        assert_eq!(past.shares[0].usual, None);
    }
}
