//! The mirror of behaviours (PLAN-4 § 5.10): what the operations say of the way of investing.
//! It measures and describes; nothing here says what to do.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;

use crate::domain::bilan::paris_day;
use crate::domain::classify::Kind;
use crate::domain::costs::Charge;
use crate::domain::perf::{self, end_of_day, Holding};
use crate::domain::positions::{position, Movement};

/// Below this number of events, a section says nothing.
const MIN_EVENTS: usize = 5;
/// A close older than this many days does not give the price of a day.
const STALE_DAYS: i64 = 7;
/// Months after a sale the price is looked at.
const HORIZONS: [u32; 4] = [1, 3, 6, 12];
/// Trading days before a purchase.
const RUN_UP: usize = 20;
/// A rise above this, in percent, before a purchase.
const RISE: f64 = 10.0;
/// Width of a bar of the histogram, and its two open ends, in percent.
const BIN: i32 = 5;
const BIN_LOW: i32 = -30;
const BIN_HIGH: i32 = 30;
/// Months of the bars of the pace.
const PACE_MONTHS: u32 = 24;

/// The instruction given to Claude with the main figures.
pub const INSTRUCTION: &str = "Commente ces mesures de comportement d'un investisseur particulier, en français, de façon neutre et pédagogique. N'indique aucun titre à acheter ou vendre et ne donne aucun conseil d'investissement personnalisé.";

/// One instrument in one account.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub account: String,
    pub isin: String,
    pub name: String,
    /// Operations, and the daily Trade Republic closes.
    pub holding: Holding,
    /// Daily closes of the candles in cache.
    pub candles: BTreeMap<NaiveDate, f64>,
    /// Times of the shares received without a payment: they are not purchases.
    pub gifts: Vec<i64>,
}

pub struct Input<'a> {
    pub lines: &'a [Line],
    /// Fees of the operations of the same accounts.
    pub charges: &'a [Charge],
    pub today: NaiveDate,
    pub value_now: f64,
}

/// Lines sold and kept on the days of a sale.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disposition {
    pub enough: bool,
    pub realised_gains: usize,
    pub paper_gains: usize,
    pub realised_losses: usize,
    pub paper_losses: usize,
    /// Share of the lines in gain that were sold, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gains_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub losses_pct: Option<f64>,
    /// Days of sale left out for lack of a close.
    pub skipped_days: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleRow {
    pub day: NaiveDate,
    pub isin: String,
    pub name: String,
    /// Received for one share.
    pub price: f64,
    /// Change of the price 1, 3, 6 and 12 months later, in percent.
    pub changes: [Option<f64>; 4],
    /// What keeping the shares three months more would have added, in euros.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AfterSales {
    pub enough: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_pct: Option<f64>,
    /// The last sale first.
    pub rows: Vec<SaleRow>,
}

/// One bar of the histogram: from `from` included to `to` excluded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<i32>,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AfterRise {
    pub enough: bool,
    pub purchases: usize,
    /// Share of the purchases made after a rise of more than 10 %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_pct: Option<f64>,
    pub bins: Vec<Bin>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Averaging {
    pub enough: bool,
    /// Purchases of a line already held, under and over its average cost.
    pub below: usize,
    pub above: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingTime {
    pub enough: bool,
    /// Positions closed with a gain and with a loss.
    pub gains: usize,
    pub losses: usize,
    /// Median days from the first purchase to the sale that closes the position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loss_days: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaceMonth {
    pub year: i32,
    pub month: u32,
    pub buys: usize,
    pub sells: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pace {
    pub enough: bool,
    /// Purchases and sales per month over the last twelve months.
    pub per_month: f64,
    /// The oldest first, the current month last.
    pub months: Vec<PaceMonth>,
    pub year: i32,
    /// Sales of the year ÷ average value of the portfolio, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turnover_pct: Option<f64>,
    /// Order fees of the year.
    pub fees: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mirror {
    pub disposition: Disposition,
    pub after_sales: AfterSales,
    pub after_rise: AfterRise,
    pub averaging: Averaging,
    pub holding_time: HoldingTime,
    pub pace: Pace,
    /// What is sent to Claude when asked; absent when no section says anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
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

fn share(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64 * 100.0)
}

/// The last close not after `day`, when it is recent enough.
pub(crate) fn close_at(closes: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<f64> {
    let (found, close) = closes.range(..=day).next_back()?;
    ((day - *found).num_days() <= STALE_DAYS).then_some(*close)
}

fn on_day(movement: &Movement) -> Option<NaiveDate> {
    paris_day(movement.ts)
}

/// Whether the price is over (`true`) or under the cost; `None` when it is the same.
fn above(price: f64, cost: f64) -> Option<bool> {
    ((price - cost).abs() > cost.abs() * 1e-9).then_some(price > cost)
}

/// 1. On each day an account sold something, every line it held counts once: sold with a gain
///    or a loss at its price of sale, else in gain or in loss at the close of the day.
fn disposition(lines: &[Line]) -> Disposition {
    let mut days: BTreeSet<(&str, NaiveDate)> = BTreeSet::new();
    for line in lines {
        for movement in &line.holding.movements {
            if let (Kind::Sell, Some(day)) = (movement.kind, on_day(movement)) {
                days.insert((&line.account, day));
            }
        }
    }
    let mut found = Disposition::default();
    'days: for (account, day) in days {
        // (sold, in gain)
        let mut counted: Vec<(bool, bool)> = Vec::new();
        for line in lines.iter().filter(|line| line.account == account) {
            let movements = &line.holding.movements;
            let (start, end) = (day.pred_opt().map_or(i64::MIN, end_of_day), end_of_day(day));
            let of_day = |movement: &&Movement| movement.ts > start && movement.ts <= end;
            let sales: Vec<&Movement> = movements
                .iter()
                .filter(of_day)
                .filter(|movement| movement.kind == Kind::Sell)
                .collect();
            if let Some(first) = sales.first() {
                // The cost just before the first sale of the day.
                let cost = position(movements.iter().take_while(|m| m.ts < first.ts)).pru;
                let shares: f64 = sales.iter().map(|sale| sale.shares).sum();
                let amount: f64 = sales.iter().map(|sale| sale.amount).sum();
                if cost > 0.0 && shares > 0.0 {
                    if let Some(gain) = above(amount / shares, cost) {
                        counted.push((true, gain));
                    }
                }
                continue;
            }
            let held = position(movements.iter().take_while(|m| m.ts <= end));
            // A line that never had a close can never be judged.
            if held.qty <= 0.0 || held.pru <= 0.0 || line.holding.closes.is_empty() {
                continue;
            }
            // Counting the sales without the lines kept would lean towards the sales.
            let Some(close) = close_at(&line.holding.closes, day) else {
                found.skipped_days += 1;
                continue 'days;
            };
            if let Some(gain) = above(close, held.pru) {
                counted.push((false, gain));
            }
        }
        for line in counted {
            match line {
                (true, true) => found.realised_gains += 1,
                (false, true) => found.paper_gains += 1,
                (true, false) => found.realised_losses += 1,
                (false, false) => found.paper_losses += 1,
            }
        }
    }
    found.gains_pct = share(
        found.realised_gains,
        found.realised_gains + found.paper_gains,
    );
    found.losses_pct = share(
        found.realised_losses,
        found.realised_losses + found.paper_losses,
    );
    found.enough = found.realised_gains + found.realised_losses >= MIN_EVENTS
        && found.gains_pct.is_some()
        && found.losses_pct.is_some();
    found
}

/// 2. What the price did after each sale.
fn after_sales(lines: &[Line], today: NaiveDate) -> AfterSales {
    let mut rows = Vec::new();
    for line in lines {
        for sale in &line.holding.movements {
            let (Kind::Sell, Some(day)) = (sale.kind, on_day(sale)) else {
                continue;
            };
            if sale.shares <= 0.0 || sale.amount <= 0.0 {
                continue;
            }
            let price = sale.amount / sale.shares;
            let later = |months: u32| {
                let target = day.checked_add_months(Months::new(months))?;
                (target < today)
                    .then(|| close_at(&line.holding.closes, target))
                    .flatten()
            };
            rows.push(SaleRow {
                day,
                isin: line.isin.clone(),
                name: line.name.clone(),
                price,
                changes: HORIZONS.map(|months| Some((later(months)? / price - 1.0) * 100.0)),
                kept: later(3).map(|close| sale.shares * close - sale.amount),
            });
        }
    }
    rows.sort_by(|a, b| b.day.cmp(&a.day).then_with(|| a.name.cmp(&b.name)));
    let three: Vec<f64> = rows.iter().filter_map(|row| row.changes[1]).collect();
    AfterSales {
        enough: three.len() >= MIN_EVENTS,
        median_pct: median(three),
        rows,
    }
}

/// The purchases of a line: shares received without a payment are not one.
fn purchases(line: &Line) -> impl Iterator<Item = &Movement> {
    line.holding
        .movements
        .iter()
        .filter(|movement| movement.kind == Kind::Buy && !line.gifts.contains(&movement.ts))
}

/// Change over the `RUN_UP` trading days before `day`.
pub(crate) fn run_up(closes: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<f64> {
    let mut before = closes.range(..day).rev();
    let (last_day, last) = before.next()?;
    if (day - *last_day).num_days() > STALE_DAYS {
        return None;
    }
    let (_, first) = before.nth(RUN_UP - 1)?;
    (*first > 0.0).then(|| (last / first - 1.0) * 100.0)
}

/// The bar a change belongs to, counted from the open one at the bottom.
fn bin_of(change: f64) -> usize {
    let inside = (BIN_HIGH - BIN_LOW) / BIN;
    // 115 over 100 is a rise of 15 %, whatever the last digit of the division says.
    let index = ((change - f64::from(BIN_LOW)) / f64::from(BIN) + 1e-9).floor() as i32;
    (index + 1).clamp(0, inside + 1) as usize
}

/// 3. What each instrument had done before it was bought.
fn after_rise(lines: &[Line]) -> AfterRise {
    let changes: Vec<f64> = lines
        .iter()
        .flat_map(|line| {
            purchases(line).filter_map(|purchase| {
                let day = on_day(purchase)?;
                run_up(&line.candles, day).or_else(|| run_up(&line.holding.closes, day))
            })
        })
        .collect();
    let edges: Vec<i32> = (BIN_LOW..=BIN_HIGH).step_by(BIN as usize).collect();
    let mut bins: Vec<Bin> = (0..=edges.len())
        .map(|index| Bin {
            from: index.checked_sub(1).map(|below| edges[below]),
            to: edges.get(index).copied(),
            count: 0,
        })
        .collect();
    for change in &changes {
        bins[bin_of(*change)].count += 1;
    }
    // A rise of exactly 10 % is not « more than 10 % », whatever the rounding says.
    let risen = changes.iter().filter(|c| **c > RISE + 1e-9).count();
    AfterRise {
        enough: changes.len() >= MIN_EVENTS,
        purchases: changes.len(),
        share_pct: share(risen, changes.len()),
        bins,
    }
}

/// A stretch during which a line was held, from its first purchase.
struct Episode<'a> {
    first: &'a Movement,
    paid: f64,
    received: f64,
}

/// Calls `step` with each operation and the position before it; returns the positions closed.
fn walk<'a>(
    movements: &'a [Movement],
    mut step: impl FnMut(&'a Movement, f64, f64, Option<&Episode<'a>>),
) -> Vec<(Episode<'a>, &'a Movement)> {
    let mut closed = Vec::new();
    let mut open: Option<Episode> = None;
    for (index, movement) in movements.iter().enumerate() {
        let before = position(&movements[..index]);
        step(movement, before.qty, before.pru, open.as_ref());
        match movement.kind {
            Kind::Buy => {
                open.get_or_insert(Episode {
                    first: movement,
                    paid: 0.0,
                    received: 0.0,
                })
                .paid += movement.amount;
            }
            Kind::Sell => {
                if let Some(episode) = open.as_mut() {
                    episode.received += movement.amount;
                }
                if position(&movements[..=index]).qty == 0.0 {
                    closed.extend(open.take().map(|episode| (episode, movement)));
                }
            }
            Kind::Dividend | Kind::Ignore => {}
        }
    }
    closed
}

/// 4 and 5. Purchases of lines already held, and how long closed positions were kept.
fn averaging_and_time(lines: &[Line]) -> (Averaging, HoldingTime) {
    let mut averaging = Averaging::default();
    let (mut gains, mut losses) = (Vec::new(), Vec::new());
    for line in lines {
        let closed = walk(&line.holding.movements, |movement, qty, pru, open| {
            let bought = movement.kind == Kind::Buy && !line.gifts.contains(&movement.ts);
            if !bought || qty <= 0.0 || pru <= 0.0 || movement.shares <= 0.0 {
                return;
            }
            // The day of the first purchase is still that purchase.
            if open.is_none_or(|episode| on_day(episode.first) == on_day(movement)) {
                return;
            }
            match above(movement.amount / movement.shares, pru) {
                Some(true) => averaging.above += 1,
                Some(false) => averaging.below += 1,
                None => {}
            }
        });
        for (episode, last) in closed {
            let (Some(from), Some(to)) = (on_day(episode.first), on_day(last)) else {
                continue;
            };
            let days = (to - from).num_days() as f64;
            match above(episode.received, episode.paid) {
                Some(true) => gains.push(days),
                Some(false) => losses.push(days),
                None => {}
            }
        }
    }
    averaging.enough = averaging.below + averaging.above >= MIN_EVENTS;
    let time = HoldingTime {
        enough: gains.len() + losses.len() >= MIN_EVENTS,
        gains: gains.len(),
        losses: losses.len(),
        gain_days: median(gains),
        loss_days: median(losses),
    };
    (averaging, time)
}

/// 6. Purchases and sales by month, rotation and fees of the year.
fn pace(input: &Input) -> Pace {
    let today = input.today;
    let first_month = today
        .with_day(1)
        .and_then(|day| day.checked_sub_months(Months::new(PACE_MONTHS - 1)))
        .unwrap_or(today);
    let mut months: Vec<PaceMonth> = (0..PACE_MONTHS)
        .filter_map(|ahead| first_month.checked_add_months(Months::new(ahead)))
        .map(|day| PaceMonth {
            year: day.year(),
            month: day.month(),
            buys: 0,
            sells: 0,
        })
        .collect();
    let year_ago = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let (mut last_twelve, mut sold) = (0, 0.0);
    for line in input.lines {
        let operations = line.holding.movements.iter().filter(|movement| {
            movement.kind == Kind::Sell
                || (movement.kind == Kind::Buy && !line.gifts.contains(&movement.ts))
        });
        for movement in operations {
            let Some(day) = on_day(movement) else {
                continue;
            };
            let sale = movement.kind == Kind::Sell;
            if day > year_ago && day <= today {
                last_twelve += 1;
            }
            if sale && day.year() == today.year() {
                sold += movement.amount;
            }
            if let Some(month) = months
                .iter_mut()
                .find(|month| (month.year, month.month) == (day.year(), day.month()))
            {
                if sale {
                    month.sells += 1;
                } else {
                    month.buys += 1;
                }
            }
        }
    }
    let holdings: Vec<Holding> = input
        .lines
        .iter()
        .map(|line| line.holding.clone())
        .collect();
    // The value of each close of the year, and of now; days with nothing held do not count.
    let values: Vec<f64> = perf::trading_days(&holdings)
        .into_iter()
        .filter(|day| day.year() == today.year() && *day < today)
        .map(|day| perf::value_at(&holdings, day))
        .chain([input.value_now])
        .filter(|value| *value > 0.0)
        .collect();
    let average = values.iter().sum::<f64>() / values.len().max(1) as f64;
    Pace {
        enough: last_twelve >= MIN_EVENTS,
        per_month: last_twelve as f64 / 12.0,
        months,
        year: today.year(),
        turnover_pct: (average > 0.0).then(|| sold / average * 100.0),
        fees: input
            .charges
            .iter()
            .filter(|charge| paris_day(charge.ts).is_some_and(|day| day.year() == today.year()))
            .map(|charge| charge.fee)
            .sum(),
    }
}

/// A number written the French way, with at most one decimal.
fn french(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    let text = if rounded.fract() == 0.0 {
        format!("{:.0}", rounded.abs())
    } else {
        format!("{:.1}", rounded.abs()).replace('.', ",")
    };
    if rounded < 0.0 {
        format!("−{text}")
    } else {
        text
    }
}

fn signed(value: f64) -> String {
    let text = french(value);
    if value > 0.0 && text != "0" {
        format!("+{text}")
    } else {
        text
    }
}

/// « 12 jours » under two months, else « 4 mois ».
fn duration(days: f64) -> String {
    if days < 60.0 {
        let days = days.round();
        let word = if days < 2.0 { "jour" } else { "jours" };
        format!("{days:.0} {word}")
    } else {
        format!("{:.0} mois", days / 30.44)
    }
}

/// The main figures only: shares, medians and numbers of operations. No amount, no name of an
/// instrument and no date.
fn question(mirror: &Mirror) -> Option<String> {
    let mut lines = Vec::new();
    let disposition = &mirror.disposition;
    if let (true, Some(gains), Some(losses)) = (
        disposition.enough,
        disposition.gains_pct,
        disposition.losses_pct,
    ) {
        lines.push(format!(
            "Les jours de vente, {} % des lignes en gain ont été vendues, contre {} % de celles en perte.",
            french(gains.round()),
            french(losses.round())
        ));
    }
    if let (true, Some(median)) = (mirror.after_sales.enough, mirror.after_sales.median_pct) {
        lines.push(format!(
            "Trois mois après une vente, la variation médiane du cours est de {} %.",
            signed(median)
        ));
    }
    if let (true, Some(share)) = (mirror.after_rise.enough, mirror.after_rise.share_pct) {
        lines.push(format!(
            "{} % des achats ont été faits après une hausse de plus de 10 % sur les 20 jours de bourse précédents.",
            french(share.round())
        ));
    }
    if mirror.averaging.enough {
        lines.push(format!(
            "Renforcements d'une ligne déjà détenue : {} sous le prix de revient, {} au-dessus.",
            mirror.averaging.below, mirror.averaging.above
        ));
    }
    let time = &mirror.holding_time;
    if time.enough {
        let kept = |days: Option<f64>| days.map_or_else(|| "aucune".to_owned(), duration);
        lines.push(format!(
            "Durée médiane de détention des positions entièrement vendues : en gain, {} ; en perte, {}.",
            kept(time.gain_days),
            kept(time.loss_days)
        ));
    }
    if mirror.pace.enough {
        lines.push(format!(
            "Rythme sur 12 mois : {} {} d'achat ou de vente par mois en moyenne.",
            french(mirror.pace.per_month),
            // As on the screen: the plural starts at two.
            if mirror.pace.per_month < 2.0 {
                "opération"
            } else {
                "opérations"
            }
        ));
    }
    (!lines.is_empty()).then(|| format!("{INSTRUCTION}\n\n- {}", lines.join("\n- ")))
}

pub fn measure(input: Input) -> Mirror {
    let (averaging, holding_time) = averaging_and_time(input.lines);
    let mut mirror = Mirror {
        disposition: disposition(input.lines),
        after_sales: after_sales(input.lines, input.today),
        after_rise: after_rise(input.lines),
        averaging,
        holding_time,
        pace: pace(&input),
        question: None,
    };
    mirror.question = question(&mirror);
    mirror
}

#[cfg(test)]
mod tests;
