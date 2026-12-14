//! Closed cycles of the Miroir (PLAN-5 § 5.8): per account and instrument, from the first share
//! held to the last one gone. It counts what happened; it says nothing of what will.

use chrono::NaiveDate;
use serde::Serialize;

use crate::domain::bilan::paris_day;
use crate::domain::classify::Kind;
use crate::domain::positions::{quantities_differ, Movement};

/// A rest smaller than this is nothing: fractions of shares do not add up to the last digit.
const EMPTY: f64 = 1e-6;
/// A result this close to zero, in euros, is neither a gain nor a loss.
const FLAT: f64 = 0.005;
/// Below this number of cycles, no statistic is shown, as elsewhere in the Miroir.
const MIN_EVENTS: usize = 5;

/// One instrument in one account.
pub struct Line<'a> {
    pub account: &'a str,
    pub isin: &'a str,
    pub name: &'a str,
    /// In date order. The amounts are those of the file: fees and taxes already counted.
    pub movements: &'a [Movement],
    /// Times of the shares received without a payment.
    pub gifts: &'a [i64],
    /// Times and amounts of the taxes withheld from sales and dividends.
    pub withheld: &'a [(i64, f64)],
    /// What Trade Republic says is held.
    pub held: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cycle {
    pub account: String,
    pub isin: String,
    pub name: String,
    pub opened: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<NaiveDate>,
    pub invested: f64,
    /// From the sales, before personal tax.
    pub received: f64,
    /// Received less invested; only for a closed cycle that can be counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<f64>,
    /// Distributions, before personal tax; not part of `result`.
    pub income: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<i64>,
    /// Why the cycle is left out of the statistics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded: Option<&'static str>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub enough: bool,
    pub count: usize,
    pub wins: usize,
    pub losses: usize,
    pub flat: usize,
    pub win_rate_pct: Option<f64>,
    pub average_gain: Option<f64>,
    /// Negative.
    pub average_loss: Option<f64>,
    pub payoff: Option<f64>,
    /// Mean result of a cycle, in euros.
    pub expectancy: Option<f64>,
    /// `None` when no loss was ever seen.
    pub profit_factor: Option<f64>,
    pub median: Option<f64>,
    pub median_days: Option<f64>,
    /// The same mean with the distributions.
    pub expectancy_with_income: Option<f64>,
    pub invested: f64,
    pub first_closed: Option<NaiveDate>,
    pub last_closed: Option<NaiveDate>,
    pub open: usize,
    pub excluded: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cycles {
    pub stats: Stats,
    /// Open cycles first, then the closed ones, the latest first.
    pub rows: Vec<Cycle>,
}

struct Running {
    cycle: Cycle,
    qty: f64,
    gift: bool,
    unpriced: bool,
    oversold: bool,
}

fn finish(running: Running, closed: Option<NaiveDate>) -> Cycle {
    let mut cycle = running.cycle;
    cycle.closed = closed;
    cycle.days = closed.map(|day| (day - cycle.opened).num_days());
    cycle.excluded = if running.gift {
        Some("titres reçus sans paiement (transfert, cadeau ou division)")
    } else if running.oversold {
        Some("historique incomplet : plus de titres vendus qu'achetés")
    } else if running.unpriced {
        Some("prix de revient manquant")
    } else {
        None
    };
    cycle.result =
        (closed.is_some() && cycle.excluded.is_none()).then_some(cycle.received - cycle.invested);
    cycle
}

/// The cycles of one line.
pub fn of_line(line: &Line) -> Vec<Cycle> {
    let tax_at = |ts: i64| -> f64 {
        line.withheld
            .iter()
            .filter(|(at, _)| *at == ts)
            .map(|(_, tax)| tax)
            .sum()
    };
    let mut found: Vec<Cycle> = Vec::new();
    let mut running: Option<Running> = None;
    let mut held = 0.0;
    for movement in line.movements {
        let Some(day) = paris_day(movement.ts) else {
            continue;
        };
        match movement.kind {
            Kind::Buy => {
                let open = running.get_or_insert_with(|| Running {
                    cycle: Cycle {
                        account: line.account.to_owned(),
                        isin: line.isin.to_owned(),
                        name: line.name.to_owned(),
                        opened: day,
                        closed: None,
                        invested: 0.0,
                        received: 0.0,
                        result: None,
                        income: 0.0,
                        days: None,
                        excluded: None,
                    },
                    qty: 0.0,
                    gift: false,
                    unpriced: false,
                    oversold: false,
                });
                open.qty += movement.shares;
                held += movement.shares;
                if line.gifts.contains(&movement.ts) {
                    open.gift = true;
                } else {
                    open.unpriced |= movement.amount <= 0.0;
                    open.cycle.invested += movement.amount;
                }
            }
            Kind::Sell => {
                held -= movement.shares;
                let Some(open) = running.as_mut() else {
                    continue;
                };
                open.qty -= movement.shares;
                open.cycle.received += movement.amount + tax_at(movement.ts);
                open.oversold |= open.qty < -EMPTY;
                if open.qty <= EMPTY {
                    held = 0.0;
                    found.extend(running.take().map(|done| finish(done, Some(day))));
                }
            }
            Kind::Dividend => {
                // Paid after the last sale, it still belongs to the cycle that earned it.
                let income = movement.amount + tax_at(movement.ts);
                if let Some(open) = running.as_mut() {
                    open.cycle.income += income;
                } else if let Some(last) = found.last_mut() {
                    last.income += income;
                }
            }
            Kind::Ignore => {}
        }
    }
    if let Some(open) = running {
        found.push(finish(open, None));
    }
    // What Trade Republic holds disagrees: something is missing from the history.
    if quantities_differ(held, line.held) {
        if let Some(last) = found.last_mut() {
            last.excluded = Some("historique incomplet : la quantité détenue ne correspond pas");
            last.result = None;
        }
    }
    found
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

pub fn stats(rows: &[Cycle]) -> Stats {
    let counted: Vec<(&Cycle, f64)> = rows
        .iter()
        .filter_map(|cycle| Some((cycle, cycle.result?)))
        .collect();
    let count = counted.len();
    let gains: Vec<f64> = counted
        .iter()
        .map(|(_, r)| *r)
        .filter(|r| *r > FLAT)
        .collect();
    let losses: Vec<f64> = counted
        .iter()
        .map(|(_, r)| *r)
        .filter(|r| *r < -FLAT)
        .collect();
    let (won, lost): (f64, f64) = (gains.iter().sum(), -losses.iter().sum::<f64>());
    let per = |sum: f64, n: usize| (n > 0).then(|| sum / n as f64);
    let average_gain = per(won, gains.len());
    let average_loss = per(-lost, losses.len());
    let closed_days = || counted.iter().filter_map(|(cycle, _)| cycle.closed);
    Stats {
        enough: count >= MIN_EVENTS,
        count,
        wins: gains.len(),
        losses: losses.len(),
        flat: count - gains.len() - losses.len(),
        win_rate_pct: per(gains.len() as f64 * 100.0, count),
        average_gain,
        average_loss,
        payoff: average_gain.zip(average_loss).map(|(g, l)| g / -l),
        expectancy: per(counted.iter().map(|(_, r)| r).sum(), count),
        profit_factor: (lost > 0.0).then(|| won / lost),
        median: median(counted.iter().map(|(_, r)| *r).collect()),
        median_days: median(
            counted
                .iter()
                .filter_map(|(cycle, _)| cycle.days.map(|days| days as f64))
                .collect(),
        ),
        expectancy_with_income: per(counted.iter().map(|(c, r)| r + c.income).sum(), count),
        invested: counted.iter().map(|(cycle, _)| cycle.invested).sum(),
        first_closed: closed_days().min(),
        last_closed: closed_days().max(),
        open: rows
            .iter()
            .filter(|cycle| cycle.closed.is_none() && cycle.excluded.is_none())
            .count(),
        excluded: rows.iter().filter(|cycle| cycle.excluded.is_some()).count(),
    }
}

pub fn measure(lines: &[Line]) -> Cycles {
    let mut rows: Vec<Cycle> = lines.iter().flat_map(of_line).collect();
    rows.sort_by(|a, b| {
        let key = |cycle: &Cycle| (cycle.closed.unwrap_or(NaiveDate::MAX), cycle.opened);
        key(b).cmp(&key(a)).then_with(|| a.name.cmp(&b.name))
    });
    Cycles {
        stats: stats(&rows),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::positions::position;

    fn at(day: i64, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts: 1_700_000_000 + day * 86_400,
            kind,
            shares,
            amount,
        }
    }

    fn line<'a>(account: &'a str, movements: &'a [Movement], held: f64) -> Line<'a> {
        Line {
            account,
            isin: "X",
            name: "Fictif",
            movements,
            gifts: &[],
            withheld: &[],
            held,
        }
    }

    fn results(gains: usize, gain: f64, losses: usize, loss: f64) -> Stats {
        let rows: Vec<Cycle> = std::iter::repeat_n(gain, gains)
            .chain(std::iter::repeat_n(-loss, losses))
            .map(|result| {
                let bought = [at(0, Kind::Buy, 1.0, 1_000.0)];
                let sold = at(1, Kind::Sell, 1.0, 1_000.0 + result);
                of_line(&line("CTO", &[bought[0], sold], 0.0)).remove(0)
            })
            .collect();
        stats(&rows)
    }

    #[test]
    fn matches_the_three_numeric_cases_of_the_plan() {
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 0.01;
        let first = results(80, 100.0, 20, 500.0);
        assert!(near(first.expectancy.map(|e| e * 100.0), -2_000.0));
        assert!(near(first.win_rate_pct, 80.0));
        let second = results(40, 300.0, 60, 100.0);
        assert!(near(second.expectancy.map(|e| e * 100.0), 6_000.0));
        let third = results(28, 245.0, 20, 165.0);
        assert!(near(third.expectancy, 74.17));
        assert!(near(third.profit_factor, 2.08));
        assert!(near(third.payoff, 245.0 / 165.0));
        // No loss: no factor, no division by zero.
        let unbeaten = results(6, 10.0, 0, 0.0);
        assert_eq!(unbeaten.profit_factor, None);
        assert_eq!(unbeaten.average_loss, None);
        assert!(!results(4, 10.0, 0, 0.0).enough);
    }

    #[test]
    fn a_partial_sale_stays_in_the_cycle_and_accounts_never_offset() {
        let pea = [
            at(0, Kind::Buy, 10.0, 1_001.0),
            at(5, Kind::Sell, 4.0, 500.0),
            at(6, Kind::Dividend, 0.0, 7.0),
            at(9, Kind::Sell, 6.0, 699.0),
            at(12, Kind::Dividend, 0.0, 3.0),
            // Bought again: a new cycle, still open.
            at(20, Kind::Buy, 2.0, 300.0),
        ];
        let cto = [at(0, Kind::Buy, 5.0, 500.0)];
        let found = measure(&[line("PEA", &pea, 2.0), line("CTO", &cto, 5.0)]);
        assert_eq!(found.rows.len(), 3);
        assert_eq!(found.stats.count, 1);
        assert_eq!(found.stats.open, 2);
        let closed = found.rows.iter().find(|c| c.closed.is_some()).unwrap();
        assert_eq!((closed.invested, closed.received), (1_001.0, 1_199.0));
        assert_eq!(closed.days, Some(9));
        assert_eq!(closed.income, 10.0);
        // The same figure as the average cost of the rest of the application.
        assert!((closed.result.unwrap() - position(&pea[..4]).realized).abs() < 1e-9);
    }

    #[test]
    fn taxes_withheld_are_given_back_and_fees_stay() {
        let movements = [at(0, Kind::Buy, 1.0, 101.0), at(1, Kind::Sell, 1.0, 109.0)];
        let withheld = [(movements[1].ts, 3.0)];
        let found = of_line(&Line {
            withheld: &withheld,
            ..line("CTO", &movements, 0.0)
        });
        assert_eq!(found[0].result, Some(11.0));
    }

    #[test]
    fn leaves_out_with_its_reason_what_cannot_be_counted() {
        let received = [at(0, Kind::Buy, 3.0, 90.0), at(1, Kind::Sell, 3.0, 120.0)];
        let gifts = [received[0].ts];
        let gift = of_line(&Line {
            gifts: &gifts,
            ..line("CTO", &received, 0.0)
        });
        assert_eq!(gift[0].result, None);
        assert!(gift[0].excluded.unwrap().starts_with("titres reçus"));
        let too_many = [at(0, Kind::Buy, 1.0, 10.0), at(1, Kind::Sell, 2.0, 30.0)];
        assert!(of_line(&line("CTO", &too_many, 0.0))[0].excluded.is_some());
        // Trade Republic holds nothing while the file says three: not an open cycle.
        let lost = [at(0, Kind::Buy, 3.0, 30.0)];
        let found = measure(&[line("CTO", &lost, 0.0)]);
        assert_eq!((found.stats.open, found.stats.excluded), (0, 1));
    }
}
