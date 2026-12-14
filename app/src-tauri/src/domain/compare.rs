//! Decisions by group and the passive reference (PLAN-5 § 5.8). Counts and medians only: no
//! cause is claimed.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Months, NaiveDate};
use serde::Serialize;

use crate::domain::bilan::{irr, paris_day};
use crate::domain::classify::Kind;
use crate::domain::mirror::{close_at, run_up};
use crate::domain::positions::{position, Movement};

const HORIZONS: [u32; 4] = [1, 3, 6, 12];
/// A rise above this, in percent, over the 20 sessions before a purchase.
const RISE: f64 = 10.0;
/// A market is agitated when the index closed this far, in percent, under its highest close of
/// the sessions before the operation. Chosen before looking at any result.
const FALL: f64 = 10.0;
const FALL_SESSIONS: usize = 60;
const YEAR: i64 = 365 * 86_400;

/// One instrument in one account.
pub struct Line<'a> {
    pub account: &'a str,
    pub isin: &'a str,
    pub category: &'static str,
    /// In date order.
    pub movements: &'a [Movement],
    /// Times of the shares received without a payment.
    pub gifts: &'a [i64],
    /// Daily Trade Republic closes: the series the price of an operation is comparable to.
    pub closes: &'a BTreeMap<NaiveDate, f64>,
    pub candles: &'a BTreeMap<NaiveDate, f64>,
    /// Value of what is held now; `None` when held and without a price.
    pub value: Option<f64>,
    /// Instants a conviction was validated.
    pub convictions: &'a [i64],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Horizon {
    pub months: u32,
    pub count: usize,
    pub median_pct: Option<f64>,
    pub excess_count: usize,
    /// Median of the change less that of the comparator over the same days.
    pub median_excess_pct: Option<f64>,
    /// Operations too recent for this horizon.
    pub open: usize,
    pub missing: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub key: &'static str,
    pub operations: usize,
    pub horizons: Vec<Horizon>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub name: &'static str,
    pub bought: f64,
    /// Sales and dividends.
    pub returned: f64,
    pub value: Option<f64>,
    /// Yearly return of the money of this category, in percent.
    pub rate_pct: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Passive {
    /// Money brought in; what a sale pays for again is not counted twice.
    pub contributed: f64,
    /// What is held now and the money left from sales and dividends.
    pub account_value: Option<f64>,
    pub reference_value: Option<f64>,
    pub account_rate_pct: Option<f64>,
    pub reference_rate_pct: Option<f64>,
    pub since: Option<NaiveDate>,
    /// What is missing to compare.
    pub missing: Option<String>,
    pub categories: Vec<Category>,
}

fn on_day(movement: &Movement) -> Option<NaiveDate> {
    paris_day(movement.ts)
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        odd if odd % 2 == 1 => Some(values[middle]),
        _ => Some((values[middle - 1] + values[middle]) / 2.0),
    }
}

/// Yearly return of dated flows ending with what remains; `None` under a year.
fn rate(mut flows: Vec<(i64, f64)>, value: Option<f64>, now: i64) -> Option<f64> {
    let first = flows.iter().map(|(ts, _)| *ts).min()?;
    if now - first < YEAR {
        return None;
    }
    flows.push((now, value?));
    irr(&flows).map(|rate| rate * 100.0)
}

fn agitated(index: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> bool {
    let before: Vec<f64> = index
        .range(..day)
        .rev()
        .take(FALL_SESSIONS)
        .map(|(_, close)| *close)
        .collect();
    if before.len() < FALL_SESSIONS {
        return false;
    }
    let highest = before.iter().copied().fold(f64::MIN, f64::max);
    before[0] <= highest * (1.0 - FALL / 100.0)
}

/// One operation and the price it was made at.
struct Decision<'a> {
    line: &'a Line<'a>,
    day: NaiveDate,
    price: f64,
}

fn group(
    key: &'static str,
    decisions: &[&Decision],
    index: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> Group {
    let horizons = HORIZONS
        .iter()
        .map(|&months| {
            let mut found = Horizon {
                months,
                ..Default::default()
            };
            let (mut changes, mut excess) = (Vec::new(), Vec::new());
            for decision in decisions {
                let Some(target) = decision.day.checked_add_months(Months::new(months)) else {
                    continue;
                };
                if target >= today {
                    found.open += 1;
                    continue;
                }
                let Some(later) = close_at(decision.line.closes, target) else {
                    found.missing += 1;
                    continue;
                };
                let change = (later / decision.price - 1.0) * 100.0;
                changes.push(change);
                if let Some((then, after)) =
                    close_at(index, decision.day).zip(close_at(index, target))
                {
                    excess.push(change - (after / then - 1.0) * 100.0);
                }
            }
            found.count = changes.len();
            found.excess_count = excess.len();
            found.median_pct = median(changes);
            found.median_excess_pct = median(excess);
            found
        })
        .collect();
    Group {
        key,
        operations: decisions.len(),
        horizons,
    }
}

/// Purchases after a rise, reinforcements under the average cost, other purchases and sales;
/// then the purchases made in an agitated market and those a conviction preceded.
pub fn groups(lines: &[Line], index: &BTreeMap<NaiveDate, f64>, today: NaiveDate) -> Vec<Group> {
    let (mut risen, mut lower, mut other, mut sold) = (vec![], vec![], vec![], vec![]);
    let (mut stormy, mut written) = (vec![], vec![]);
    let mut decisions = Vec::new();
    for line in lines {
        for movement in line.movements {
            let bought = movement.kind == Kind::Buy && !line.gifts.contains(&movement.ts);
            if !(bought || movement.kind == Kind::Sell)
                || movement.shares <= 0.0
                || movement.amount <= 0.0
            {
                continue;
            }
            let Some(day) = on_day(movement) else {
                continue;
            };
            let price = movement.amount / movement.shares;
            decisions.push((Decision { line, day, price }, movement, bought));
        }
    }
    for (decision, movement, bought) in &decisions {
        if !bought {
            sold.push(decision);
            continue;
        }
        let line = decision.line;
        let rose = run_up(line.candles, decision.day)
            .or_else(|| run_up(line.closes, decision.day))
            .is_some_and(|change| change > RISE + 1e-9);
        let held = position(
            line.movements
                .iter()
                .take_while(|m| on_day(m).is_some_and(|day| day < decision.day)),
        );
        if rose {
            risen.push(decision);
        } else if held.qty > 0.0 && decision.price < held.pru {
            lower.push(decision);
        } else {
            other.push(decision);
        }
        if agitated(index, decision.day) {
            stormy.push(decision);
        }
        // A conviction written afterwards says nothing of this purchase.
        if line.convictions.iter().any(|at| *at <= movement.ts) {
            written.push(decision);
        }
    }
    [
        ("AFTER_RISE", risen),
        ("LOWER", lower),
        ("OTHER_BUYS", other),
        ("SALES", sold),
        ("AGITATED", stormy),
        ("CONVICTION", written),
    ]
    .into_iter()
    .map(|(key, found)| group(key, &found, index, today))
    .collect()
}

/// The money brought in, dated, and what of it is left aside: a purchase first uses what the
/// sales and dividends of the account brought back.
fn contributions(lines: &[Line]) -> (Vec<(i64, NaiveDate, f64)>, f64) {
    let accounts: BTreeSet<&str> = lines.iter().map(|line| line.account).collect();
    let (mut brought, mut aside) = (Vec::new(), 0.0);
    for account in accounts {
        let mut operations: Vec<(NaiveDate, bool, &Movement, bool)> = lines
            .iter()
            .filter(|line| line.account == account)
            .flat_map(|line| {
                line.movements.iter().filter_map(|movement| {
                    let gift = line.gifts.contains(&movement.ts);
                    // Money coming back counts before the purchases of the same day.
                    Some((
                        on_day(movement)?,
                        movement.kind == Kind::Buy,
                        movement,
                        gift,
                    ))
                })
            })
            .collect();
        operations.sort_by_key(|(day, buy, movement, _)| (*day, *buy, movement.ts));
        let mut pocket = 0.0;
        for (day, _, movement, gift) in operations {
            match movement.kind {
                // Shares received are brought in as they are.
                Kind::Buy if gift => brought.push((movement.ts, day, movement.amount)),
                Kind::Buy => {
                    let used = f64::min(pocket, movement.amount);
                    pocket -= used;
                    if movement.amount - used > 1e-9 {
                        brought.push((movement.ts, day, movement.amount - used));
                    }
                }
                Kind::Sell | Kind::Dividend => pocket += movement.amount,
                Kind::Ignore => {}
            }
        }
        aside += pocket;
    }
    brought.sort_by_key(|(ts, ..)| *ts);
    (brought, aside)
}

fn categories(lines: &[Line], now: i64) -> Vec<Category> {
    let names: BTreeSet<&'static str> = lines.iter().map(|line| line.category).collect();
    names
        .into_iter()
        .map(|name| {
            let mine = || lines.iter().filter(move |line| line.category == name);
            let flows: Vec<(i64, f64)> = mine()
                .flat_map(|line| line.movements)
                .filter_map(|movement| match movement.kind {
                    Kind::Buy => Some((movement.ts, -movement.amount)),
                    Kind::Sell | Kind::Dividend => Some((movement.ts, movement.amount)),
                    Kind::Ignore => None,
                })
                .collect();
            let value = mine().map(|line| line.value).sum::<Option<f64>>();
            Category {
                name,
                bought: -flows.iter().map(|(_, a)| a.min(0.0)).sum::<f64>(),
                returned: flows.iter().map(|(_, a)| a.max(0.0)).sum(),
                value,
                rate_pct: rate(flows, value, now),
            }
        })
        .collect()
}

/// The same money, on the same days, in the index. No fee, fractions allowed; a day without a
/// close takes the last one of the week before.
pub fn passive(lines: &[Line], index: &BTreeMap<NaiveDate, f64>, now: i64) -> Passive {
    let (brought, aside) = contributions(lines);
    let held = lines.iter().map(|line| line.value).sum::<Option<f64>>();
    let mut found = Passive {
        contributed: brought.iter().map(|(.., amount)| amount).sum(),
        account_value: held.map(|held| held + aside),
        since: brought.first().map(|(_, day, _)| *day),
        categories: categories(lines, now),
        ..Default::default()
    };
    if brought.is_empty() {
        found.missing = Some("aucun apport à rejouer".to_owned());
        return found;
    }
    let mut parts = 0.0;
    for (_, day, amount) in &brought {
        match close_at(index, *day) {
            Some(close) if close > 0.0 => parts += amount / close,
            _ => {
                found.missing = Some(format!(
                    "pas de cours de la référence autour du {}",
                    day.format("%d/%m/%Y")
                ));
                return found;
            }
        }
    }
    found.reference_value = index.values().next_back().map(|close| parts * close);
    if found.account_value.is_none() {
        found.missing = Some("le cours actuel d'une ligne détenue manque".to_owned());
    }
    let flows = || brought.iter().map(|(ts, _, a)| (*ts, -a)).collect();
    found.account_rate_pct = rate(flows(), found.account_value, now);
    found.reference_rate_pct = rate(flows(), found.reference_value, now);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::perf::end_of_day;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn at(text: &str, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts: end_of_day(day(text)) - 7_200,
            kind,
            shares,
            amount,
        }
    }

    /// An index that goes from 100 to 200 on 2025-01-01 and stays there.
    fn index() -> BTreeMap<NaiveDate, f64> {
        let mut closes = BTreeMap::new();
        let mut date = day("2023-12-01");
        while date < day("2026-12-01") {
            closes.insert(
                date,
                if date < day("2025-01-01") {
                    100.0
                } else {
                    200.0
                },
            );
            date = date.succ_opt().unwrap();
        }
        closes
    }

    fn line<'a>(
        movements: &'a [Movement],
        closes: &'a BTreeMap<NaiveDate, f64>,
        value: f64,
    ) -> Line<'a> {
        Line {
            account: "CTO",
            isin: "X",
            category: "Actions",
            movements,
            gifts: &[],
            closes,
            candles: closes,
            value: Some(value),
            convictions: &[],
        }
    }

    #[test]
    fn a_contribution_creates_no_performance_and_a_sale_no_new_one() {
        let closes = index();
        let now = end_of_day(day("2026-11-30"));
        // Two contributions; the line followed the index exactly.
        let bought = [
            at("2024-01-10", Kind::Buy, 10.0, 1_000.0),
            at("2025-06-10", Kind::Buy, 5.0, 1_000.0),
        ];
        let found = passive(&[line(&bought, &closes, 3_000.0)], &closes, now);
        assert_eq!(found.contributed, 2_000.0);
        assert_eq!(found.reference_value, Some(3_000.0));
        assert!((found.account_rate_pct.unwrap() - found.reference_rate_pct.unwrap()).abs() < 1e-6);
        // Sold and bought again with the proceeds: the reference gets nothing more.
        let traded = [
            at("2024-01-10", Kind::Buy, 10.0, 1_000.0),
            at("2025-02-10", Kind::Sell, 10.0, 2_000.0),
            at("2025-02-10", Kind::Buy, 8.0, 1_600.0),
        ];
        let found = passive(&[line(&traded, &closes, 1_600.0)], &closes, now);
        assert_eq!(found.contributed, 1_000.0);
        assert_eq!(found.reference_value, Some(2_000.0));
        // The 400 left aside still belong to the account.
        assert_eq!(found.account_value, Some(2_000.0));
        // Without a price there is no comparison rather than a zero.
        let mut unpriced = line(&traded, &closes, 0.0);
        unpriced.value = None;
        let found = passive(&[unpriced], &closes, now);
        assert_eq!(found.account_value, None);
        assert!(found.missing.is_some());
    }

    #[test]
    fn groups_each_purchase_once_and_leaves_open_horizons_open() {
        let closes = index();
        let today = day("2026-11-30");
        let movements = [
            at("2024-01-10", Kind::Buy, 1.0, 150.0),
            // Under the cost of 150.
            at("2024-03-11", Kind::Buy, 1.0, 100.0),
            at("2026-10-05", Kind::Sell, 1.0, 210.0),
        ];
        let conviction = [movements[1].ts - 10];
        let mut one = line(&movements, &closes, 200.0);
        one.convictions = &conviction;
        let found = groups(&[one], &closes, today);
        let counts: Vec<(&str, usize)> = found.iter().map(|g| (g.key, g.operations)).collect();
        assert_eq!(
            counts,
            [
                ("AFTER_RISE", 0),
                ("LOWER", 1),
                ("OTHER_BUYS", 1),
                ("SALES", 1),
                ("AGITATED", 0),
                // Written before the second purchase only.
                ("CONVICTION", 1),
            ]
        );
        let sales = &found[3].horizons;
        assert_eq!((sales[0].count, sales[0].open), (1, 0));
        assert_eq!((sales[1].count, sales[1].open), (0, 1));
        // 100 paid, 200 a year later, while the index doubled.
        let lower = &found[1].horizons[3];
        assert_eq!(lower.median_pct, Some(100.0));
        assert_eq!(lower.median_excess_pct, Some(0.0));
    }
}
