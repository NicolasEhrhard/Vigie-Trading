//! Tax estimate of a calendar year (§ 6.2). An indication for a French tax resident, computed
//! from the operations synchronised from Trade Republic only.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;

use crate::domain::bilan::paris_day;
use crate::domain::classify::Kind;
use crate::domain::positions::{position, Movement};

/// Ceiling of the payments into a PEA.
pub const PEA_CEILING: f64 = 150_000.0;
/// Disposals of crypto-assets up to this total in a year are exempt.
pub const CRYPTO_THRESHOLD: f64 = 305.0;
/// Losses of the CTO can be set off for this many years after their own.
const CARRY_YEARS: i32 = 10;
/// `tr_type` of the interest on cash.
pub const INTEREST: &str = "INTEREST_PAYMENT";
/// `tr_type` of the cash that arrives on the PEA.
pub const PEA_DEPOSIT: &str = "TRANSFER_IN";
const EPSILON: f64 = 1e-9;

pub const DIVIDENDS_CTO: &str = "Dividendes du CTO";
pub const DIVIDENDS_PEA: &str = "Dividendes du PEA";
pub const INTERESTS: &str = "Intérêts des espèces";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Account {
    Pea,
    Cto,
    Crypto,
}

impl Account {
    /// From the `accounts.kind` column.
    pub fn from_kind(kind: &str) -> Self {
        match kind {
            "PEA" => Account::Pea,
            "CTO" => Account::Cto,
            _ => Account::Crypto,
        }
    }
}

/// One operation, in date order, whatever its type (cash movements included).
#[derive(Debug, Clone)]
pub struct Op {
    pub ts: i64,
    pub account: Account,
    pub isin: Option<String>,
    pub name: String,
    pub kind: Kind,
    /// Raw Trade Republic type.
    pub tr_type: String,
    pub shares: f64,
    /// In euros, as stored: net of fees for a sale, net of tax for a dividend.
    pub amount: f64,
    /// Tax withheld, positive.
    pub tax: f64,
}

/// Rates in percent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rates {
    pub ir: f64,
    pub ps: f64,
}

impl Rates {
    /// Rates used until the user changes them: 12.8 % of income tax, and social levies of
    /// 17.2 % up to 2025 and 18.6 % from 2026.
    pub fn default_for(year: i32) -> Self {
        Rates {
            ir: 12.8,
            ps: if year >= 2026 { 18.6 } else { 17.2 },
        }
    }

    /// Flat rate on capital income.
    pub fn total(self) -> f64 {
        self.ir + self.ps
    }
}

fn year_of(ts: i64) -> Option<i32> {
    paris_day(ts).map(|day| day.year())
}

// ---- a. Sales of the CTO ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CtoSale {
    #[serde(skip)]
    pub ts: i64,
    pub day: NaiveDate,
    pub name: String,
    pub isin: String,
    pub qty: f64,
    /// Net of fees.
    pub proceeds: f64,
    /// Weighted average cost just before the sale.
    pub pmp: f64,
    pub cost: f64,
    pub gain: f64,
}

/// Every sale of the CTO since the beginning, in date order.
pub fn cto_sales_all(ops: &[Op]) -> Vec<CtoSale> {
    let mut by_instrument: BTreeMap<&str, Vec<(&Op, Movement)>> = BTreeMap::new();
    for op in ops {
        let (Account::Cto, Some(isin), Kind::Buy | Kind::Sell) = (op.account, &op.isin, op.kind)
        else {
            continue;
        };
        by_instrument.entry(isin).or_default().push((
            op,
            Movement {
                ts: op.ts,
                kind: op.kind,
                shares: op.shares,
                amount: op.amount,
            },
        ));
    }
    let mut sales = Vec::new();
    for (isin, list) in by_instrument {
        let movements: Vec<Movement> = list.iter().map(|(_, movement)| *movement).collect();
        for (index, (op, movement)) in list.iter().enumerate() {
            let (Kind::Sell, Some(day)) = (movement.kind, paris_day(op.ts)) else {
                continue;
            };
            let pmp = position(&movements[..index]).pru;
            let cost = pmp * movement.shares;
            sales.push(CtoSale {
                ts: op.ts,
                day,
                name: op.name.clone(),
                isin: isin.to_owned(),
                qty: movement.shares,
                proceeds: movement.amount,
                pmp,
                cost,
                gain: movement.amount - cost,
            });
        }
    }
    sales.sort_by(|a, b| a.ts.cmp(&b.ts).then_with(|| a.isin.cmp(&b.isin)));
    sales
}

/// Net result of the CTO sales of each year.
pub fn results_by_year(sales: &[CtoSale]) -> BTreeMap<i32, f64> {
    let mut results = BTreeMap::new();
    for sale in sales {
        *results.entry(sale.day.year()).or_insert(0.0) += sale.gain;
    }
    results
}

// ---- b. Disposals of crypto-assets ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CryptoSale {
    #[serde(skip)]
    pub ts: i64,
    pub day: NaiveDate,
    pub name: String,
    pub isin: String,
    /// Price of the disposal (C).
    pub proceeds: f64,
    /// Overall value of the crypto portfolio just before the sale (V).
    pub portfolio_value: f64,
    /// Total acquisition price before the sale (PTA).
    pub acquisition_before: f64,
    /// Part of the acquisition price charged to this sale.
    pub part: f64,
    pub gain: f64,
}

/// Closes by instrument, then by day.
pub type Closes = HashMap<String, BTreeMap<NaiveDate, f64>>;

/// Disposals against euros since the beginning, by the method of article 150 VH bis of the
/// French tax code. `closes` values the other assets held on the day of a sale.
pub fn crypto_sales_all(ops: &[Op], closes: &Closes) -> Vec<CryptoSale> {
    let mut acquisition = 0.0_f64;
    let mut held: BTreeMap<&str, f64> = BTreeMap::new();
    let mut sales = Vec::new();
    for op in ops {
        let (Account::Crypto, Some(isin), Kind::Buy | Kind::Sell, Some(day)) =
            (op.account, op.isin.as_deref(), op.kind, paris_day(op.ts))
        else {
            continue;
        };
        match op.kind {
            Kind::Buy => {
                acquisition += op.amount;
                *held.entry(isin).or_insert(0.0) += op.shares;
            }
            _ => {
                if op.shares <= 0.0 {
                    continue;
                }
                let proceeds = op.amount;
                let sold_price = proceeds / op.shares;
                let value: f64 = held
                    .iter()
                    .filter(|(_, qty)| **qty > EPSILON)
                    .map(|(held_isin, qty)| {
                        if *held_isin == isin {
                            return qty * sold_price;
                        }
                        let close = closes
                            .get(*held_isin)
                            .and_then(|days| days.range(..=day).next_back())
                            .map_or(0.0, |(_, close)| *close);
                        qty * close
                    })
                    .sum();
                let part = if value > 0.0 {
                    acquisition * proceeds / value
                } else {
                    0.0
                };
                sales.push(CryptoSale {
                    ts: op.ts,
                    day,
                    name: op.name.clone(),
                    isin: isin.to_owned(),
                    proceeds,
                    portfolio_value: value,
                    acquisition_before: acquisition,
                    part,
                    gain: proceeds - part,
                });
                acquisition -= part;
                let qty = held.entry(isin).or_insert(0.0);
                *qty -= op.shares;
                if *qty < EPSILON {
                    *qty = 0.0;
                }
            }
        }
    }
    sales
}

/// The disposals of one year, with the exemption.
#[derive(Debug, Clone, PartialEq)]
pub struct CryptoYear {
    pub rows: Vec<CryptoSale>,
    pub proceeds: f64,
    pub gain: f64,
    /// Disposals of the year total at most 305 €: no tax.
    pub exempt: bool,
}

pub fn crypto_year(all: &[CryptoSale], year: i32) -> CryptoYear {
    let rows: Vec<CryptoSale> = all
        .iter()
        .filter(|sale| sale.day.year() == year)
        .cloned()
        .collect();
    let proceeds: f64 = rows.iter().map(|sale| sale.proceeds).sum();
    let gain: f64 = rows.iter().map(|sale| sale.gain).sum();
    CryptoYear {
        exempt: !rows.is_empty() && proceeds <= CRYPTO_THRESHOLD + EPSILON,
        rows,
        proceeds,
        gain,
    }
}

// ---- c. Dividends and interest ----

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IncomeLine {
    pub label: &'static str,
    pub gross: f64,
    pub withheld: f64,
    pub net: f64,
}

/// Dividends of the CTO, dividends of the PEA and interest on cash, for the lines that have
/// at least one operation in the year.
///
/// The amount of a dividend is stored net of tax, so its gross is the amount plus the tax. The
/// amount of an interest line is stored as the file gives it, before tax: its net is the amount
/// minus the tax.
pub fn income(ops: &[Op], year: i32) -> Vec<IncomeLine> {
    let mut lines: Vec<(&'static str, f64, f64, f64, usize)> =
        [DIVIDENDS_CTO, DIVIDENDS_PEA, INTERESTS]
            .into_iter()
            .map(|label| (label, 0.0, 0.0, 0.0, 0))
            .collect();
    for op in ops.iter().filter(|op| year_of(op.ts) == Some(year)) {
        let (index, gross, net) = if op.tr_type == INTEREST {
            (2, op.amount, op.amount - op.tax)
        } else if op.kind == Kind::Dividend {
            let index = usize::from(op.account == Account::Pea);
            (index, op.amount + op.tax, op.amount)
        } else {
            continue;
        };
        let line = &mut lines[index];
        line.1 += gross;
        line.2 += op.tax;
        line.3 += net;
        line.4 += 1;
    }
    lines
        .into_iter()
        .filter(|line| line.4 > 0)
        .map(|(label, gross, withheld, net, _)| IncomeLine {
            label,
            gross,
            withheld,
            net,
        })
        .collect()
}

// ---- d. Losses to carry forward (CTO) ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loss {
    /// Year of origin.
    pub year: i32,
    pub amount: f64,
    /// Set off until the end of the year asked for.
    pub used: f64,
    pub left: f64,
    pub usable_until: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Carry {
    pub losses: Vec<Loss>,
    /// Set off during the year asked for.
    pub used_in_year: f64,
}

/// `results`: net result of the CTO sales of each year. The years go from the first one to
/// `year`; a gain sets off the oldest losses first, within the ten years.
pub fn carry(results: &BTreeMap<i32, f64>, year: i32) -> Carry {
    let mut losses: Vec<Loss> = Vec::new();
    let mut used_in_year = 0.0;
    let Some(first) = results.keys().next().copied() else {
        return Carry {
            losses,
            used_in_year,
        };
    };
    for current in first..=year {
        let result = results.get(&current).copied().unwrap_or(0.0);
        if result < 0.0 {
            losses.push(Loss {
                year: current,
                amount: -result,
                used: 0.0,
                left: -result,
                usable_until: current + CARRY_YEARS,
            });
        } else if result > 0.0 {
            let mut to_set_off = result;
            for loss in losses
                .iter_mut()
                .filter(|loss| current <= loss.usable_until)
            {
                let taken = loss.left.min(to_set_off);
                loss.left -= taken;
                loss.used += taken;
                to_set_off -= taken;
                if current == year {
                    used_in_year += taken;
                }
            }
        }
    }
    Carry {
        losses,
        used_in_year,
    }
}

// ---- e. PEA ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pea {
    /// Opening date: the oldest of the date given by the user and the first operation.
    pub opened: Option<NaiveDate>,
    pub five_years: Option<NaiveDate>,
    pub before_five_years: bool,
    /// Payments made into the plan, those before Trade Republic included.
    pub deposits: f64,
    pub ceiling_left: f64,
    pub value: f64,
    pub gain: f64,
    /// Tax if everything were withdrawn today.
    pub withdrawal_tax: f64,
    /// A withdrawal before five years closes the plan.
    pub plan_would_close: bool,
    /// What the user typed, to fill the fields again.
    pub prior_deposits: f64,
    pub open_date_setting: Option<NaiveDate>,
}

pub struct PeaInput {
    pub open_date: Option<NaiveDate>,
    pub prior_deposits: f64,
    /// Current value of the plan.
    pub value: f64,
}

pub fn pea(ops: &[Op], input: &PeaInput, today: NaiveDate, rates: Rates) -> Pea {
    let first = ops
        .iter()
        .filter(|op| op.account == Account::Pea)
        .find_map(|op| paris_day(op.ts));
    let opened = [first, input.open_date].into_iter().flatten().min();
    let five_years = opened.and_then(|day| day.checked_add_months(Months::new(60)));
    let before_five_years = five_years.is_none_or(|day| today < day);
    let deposits = ops
        .iter()
        .filter(|op| op.account == Account::Pea && op.tr_type == PEA_DEPOSIT)
        .map(|op| op.amount)
        .sum::<f64>()
        + input.prior_deposits;
    let gain = input.value - deposits;
    let rate = if before_five_years {
        rates.total()
    } else {
        rates.ps
    };
    Pea {
        opened,
        five_years,
        before_five_years,
        deposits,
        ceiling_left: (PEA_CEILING - deposits).max(0.0),
        value: input.value,
        gain,
        withdrawal_tax: gain.max(0.0) * rate / 100.0,
        plan_would_close: before_five_years,
        prior_deposits: input.prior_deposits,
        open_date_setting: input.open_date,
    }
}

// ---- f. If I sold today ----

/// A line of the CTO held now.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldLine {
    pub name: String,
    pub isin: String,
    pub qty: f64,
    pub value: f64,
    /// Weighted average cost of one share.
    pub pmp: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhatIfLine {
    pub name: String,
    pub isin: String,
    pub qty: f64,
    pub value: f64,
    pub pmp: f64,
    pub latent: f64,
    pub tax: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WhatIf {
    pub lines: Vec<WhatIfLine>,
    /// Gains and losses offset against each other.
    pub latent: f64,
    pub tax: f64,
}

pub fn what_if(held: &[HeldLine], rates: Rates) -> WhatIf {
    let lines: Vec<WhatIfLine> = held
        .iter()
        .map(|line| {
            let latent = line.value - line.pmp * line.qty;
            WhatIfLine {
                name: line.name.clone(),
                isin: line.isin.clone(),
                qty: line.qty,
                value: line.value,
                pmp: line.pmp,
                latent,
                tax: latent.max(0.0) * rates.total() / 100.0,
            }
        })
        .collect();
    let latent: f64 = lines.iter().map(|line| line.latent).sum();
    WhatIf {
        lines,
        latent,
        tax: latent.max(0.0) * rates.total() / 100.0,
    }
}

// ---- g. Summary ----

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub cto_net: f64,
    pub cto_sales: usize,
    /// Gain counted in the tax: zero when exempt.
    pub crypto_net: f64,
    /// Gain of the disposals, before the exemption.
    pub crypto_gain: f64,
    pub crypto_proceeds: f64,
    pub crypto_sales: usize,
    pub crypto_exempt: bool,
    pub dividends_gross: f64,
    pub interest_gross: f64,
    pub withheld: f64,
    pub carry_used: f64,
    /// Taxable amount.
    pub base: f64,
    pub tax_left: f64,
}

pub fn summary(
    cto_net: f64,
    cto_sales: usize,
    crypto: &CryptoYear,
    income: &[IncomeLine],
    carry_used: f64,
    rates: Rates,
) -> Summary {
    let gross_of = |label: &str| {
        income
            .iter()
            .find(|line| line.label == label)
            .map_or(0.0, |line| line.gross)
    };
    let crypto_net = if crypto.exempt { 0.0 } else { crypto.gain };
    let dividends_gross = gross_of(DIVIDENDS_CTO);
    let interest_gross = gross_of(INTERESTS);
    let withheld: f64 = income.iter().map(|line| line.withheld).sum();
    let base =
        (cto_net - carry_used).max(0.0) + crypto_net.max(0.0) + dividends_gross + interest_gross;
    Summary {
        cto_net,
        cto_sales,
        crypto_net,
        crypto_gain: crypto.gain,
        crypto_proceeds: crypto.proceeds,
        crypto_sales: crypto.rows.len(),
        crypto_exempt: crypto.exempt,
        dividends_gross,
        interest_gross,
        withheld,
        carry_used,
        base,
        tax_left: (base * rates.total() / 100.0 - withheld).max(0.0),
    }
}

// ---- Everything for one year ----

/// What `tax_year` answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxYear {
    /// Years with at least one operation that counts, oldest first.
    pub years: Vec<i32>,
    pub summary: Summary,
    pub cto_sales: Vec<CtoSale>,
    pub crypto_sales: Vec<CryptoSale>,
    pub income: Vec<IncomeLine>,
    pub carry: Vec<Loss>,
    pub pea: Pea,
    pub what_if: WhatIf,
    pub rates: Rates,
}

pub struct Inputs<'a> {
    pub year: i32,
    pub today: NaiveDate,
    pub rates: Rates,
    pub pea: PeaInput,
    pub held: &'a [HeldLine],
    pub closes: &'a Closes,
}

/// Years with a purchase, a sale, a dividend or an interest.
fn years_with_operations(ops: &[Op]) -> Vec<i32> {
    ops.iter()
        .filter(|op| op.kind != Kind::Ignore || op.tr_type == INTEREST)
        .filter_map(|op| year_of(op.ts))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// `ops` must be in date order.
pub fn estimate(ops: &[Op], inputs: &Inputs<'_>) -> TaxYear {
    let all_cto = cto_sales_all(ops);
    let results = results_by_year(&all_cto);
    let cto_sales: Vec<CtoSale> = all_cto
        .into_iter()
        .filter(|sale| sale.day.year() == inputs.year)
        .collect();
    let cto_net: f64 = cto_sales.iter().map(|sale| sale.gain).sum();
    let carried = carry(&results, inputs.year);
    let crypto = crypto_year(&crypto_sales_all(ops, inputs.closes), inputs.year);
    let income = income(ops, inputs.year);
    TaxYear {
        years: years_with_operations(ops),
        summary: summary(
            cto_net,
            cto_sales.len(),
            &crypto,
            &income,
            carried.used_in_year,
            inputs.rates,
        ),
        cto_sales,
        crypto_sales: crypto.rows,
        income,
        carry: carried.losses,
        pea: pea(ops, &inputs.pea, inputs.today, inputs.rates),
        what_if: what_if(inputs.held, inputs.rates),
        rates: inputs.rates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::perf::end_of_day;

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    /// Midday of a Paris day.
    fn at(year: i32, month: u32, number: u32) -> i64 {
        end_of_day(day(year, month, number)) - 12 * 3600
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-6
    }

    fn op(account: Account, isin: &str, kind: Kind, ts: i64, shares: f64, amount: f64) -> Op {
        Op {
            ts,
            account,
            isin: Some(isin.to_owned()),
            name: isin.to_owned(),
            kind,
            tr_type: match kind {
                Kind::Buy => "BUY",
                Kind::Sell => "SELL",
                Kind::Dividend => "DIVIDEND",
                Kind::Ignore => "TRANSFER_IN",
            }
            .to_owned(),
            shares,
            amount,
            tax: 0.0,
        }
    }

    #[test]
    fn a_sale_of_the_cto_uses_the_weighted_average_cost() {
        let ops = [
            op(Account::Cto, "FR1", Kind::Buy, at(2026, 1, 5), 10.0, 1001.0),
            op(Account::Cto, "FR1", Kind::Buy, at(2026, 2, 5), 10.0, 1201.0),
            op(Account::Cto, "FR1", Kind::Sell, at(2026, 3, 5), 5.0, 700.0),
            // Neither the PEA nor a crypto-asset counts here.
            op(Account::Pea, "FR2", Kind::Buy, at(2026, 1, 5), 1.0, 10.0),
            op(Account::Pea, "FR2", Kind::Sell, at(2026, 3, 5), 1.0, 99.0),
        ];
        let sales = cto_sales_all(&ops);
        assert_eq!(sales.len(), 1);
        assert!(near(sales[0].pmp, 110.10));
        assert!(near(sales[0].cost, 550.50));
        assert!(near(sales[0].gain, 149.50));
        assert!(near(sales[0].proceeds, 700.0));
        assert_eq!(sales[0].day, day(2026, 3, 5));
    }

    const BTC: &str = "XF000BTC0001";
    const ETH: &str = "XF000ETH0001";

    fn crypto_closes() -> Closes {
        HashMap::from([(
            ETH.to_owned(),
            BTreeMap::from([(day(2026, 3, 1), 1000.0), (day(2026, 4, 1), 1200.0)]),
        )])
    }

    fn crypto_ops() -> Vec<Op> {
        vec![
            op(
                Account::Crypto,
                BTC,
                Kind::Buy,
                at(2026, 1, 10),
                1.0,
                1000.0,
            ),
            op(
                Account::Crypto,
                ETH,
                Kind::Buy,
                at(2026, 1, 11),
                1.0,
                1000.0,
            ),
            op(Account::Crypto, BTC, Kind::Sell, at(2026, 3, 1), 0.5, 750.0),
            op(Account::Crypto, BTC, Kind::Sell, at(2026, 4, 1), 0.5, 800.0),
        ]
    }

    #[test]
    fn crypto_disposals_follow_article_150_vh_bis() {
        let sales = crypto_sales_all(&crypto_ops(), &crypto_closes());
        assert_eq!(sales.len(), 2);
        // 0.5 BTC for 750: BTC held 1 at 1500, ETH worth 1000.
        assert!(near(sales[0].portfolio_value, 2500.0));
        assert!(near(sales[0].acquisition_before, 2000.0));
        assert!(near(sales[0].part, 600.0));
        assert!(near(sales[0].gain, 150.0));
        // PTA after the first sale: 2000 - 600.
        assert!(near(sales[1].acquisition_before, 1400.0));
        // The rest of the BTC for 800, ETH worth 1200.
        assert!(near(sales[1].portfolio_value, 2000.0));
        assert!(near(sales[1].part, 560.0));
        assert!(near(sales[1].gain, 240.0));
        assert!(near(sales[1].acquisition_before - sales[1].part, 840.0));
    }

    #[test]
    fn crypto_disposals_up_to_305_euros_are_exempt() {
        let ops = vec![
            op(Account::Crypto, BTC, Kind::Buy, at(2026, 1, 10), 2.0, 100.0),
            op(Account::Crypto, BTC, Kind::Sell, at(2026, 2, 1), 1.0, 100.0),
            op(Account::Crypto, BTC, Kind::Sell, at(2026, 3, 1), 1.0, 205.0),
        ];
        let all = crypto_sales_all(&ops, &Closes::new());
        let year = crypto_year(&all, 2026);
        assert!(near(year.proceeds, 305.0));
        assert!(year.exempt);
        // One cent more and the year is taxed. No disposal, nothing to exempt.
        let mut above = all.clone();
        above[1].proceeds += 0.01;
        assert!(!crypto_year(&above, 2026).exempt);
        assert!(!crypto_year(&all, 2025).exempt);
    }

    #[test]
    fn losses_are_set_off_oldest_first() {
        let results =
            BTreeMap::from([(2022, -500.0), (2023, 200.0), (2024, -100.0), (2025, 350.0)]);
        let result = carry(&results, 2025);
        assert_eq!(result.losses.len(), 2);
        let (first, second) = (&result.losses[0], &result.losses[1]);
        assert_eq!((first.year, first.usable_until), (2022, 2032));
        assert!(near(first.amount, 500.0) && near(first.left, 0.0) && near(first.used, 500.0));
        assert_eq!((second.year, second.usable_until), (2024, 2034));
        assert!(near(second.left, 50.0) && near(second.used, 50.0));
        assert!(near(result.used_in_year, 350.0));
        // At the end of 2023 only 200 had been set off.
        let before = carry(&results, 2023);
        assert!(near(before.losses[0].left, 300.0));
        assert!(near(before.used_in_year, 200.0));
    }

    #[test]
    fn a_loss_expires_after_ten_years() {
        let results = BTreeMap::from([(2010, -100.0), (2021, 80.0)]);
        let result = carry(&results, 2021);
        assert_eq!(result.losses[0].usable_until, 2020);
        assert!(near(result.losses[0].left, 100.0));
        assert!(near(result.used_in_year, 0.0));
    }

    #[test]
    fn the_pea_reaches_five_years_after_its_first_operation() {
        let rates = Rates { ir: 12.8, ps: 18.6 };
        let mut deposit = op(Account::Pea, "", Kind::Ignore, at(2022, 3, 15), 0.0, 5000.0);
        deposit.isin = None;
        let ops = [
            deposit,
            op(Account::Pea, "FR1", Kind::Buy, at(2022, 3, 16), 1.0, 4000.0),
        ];
        let input = PeaInput {
            open_date: None,
            prior_deposits: 1000.0,
            value: 8000.0,
        };
        let plan = pea(&ops, &input, day(2026, 11, 30), rates);
        assert_eq!(plan.opened, Some(day(2022, 3, 15)));
        assert_eq!(plan.five_years, Some(day(2027, 3, 15)));
        assert!(plan.before_five_years && plan.plan_would_close);
        assert!(near(plan.deposits, 6000.0));
        assert!(near(plan.ceiling_left, 144_000.0));
        assert!(near(plan.gain, 2000.0));
        assert!(near(plan.withdrawal_tax, 2000.0 * 31.4 / 100.0));

        // The date typed by the user wins when it is older.
        let older = PeaInput {
            open_date: Some(day(2019, 6, 1)),
            ..input
        };
        let plan = pea(&ops, &older, day(2026, 11, 30), rates);
        assert_eq!(plan.opened, Some(day(2019, 6, 1)));
        assert!(!plan.before_five_years && !plan.plan_would_close);
        assert!(near(plan.withdrawal_tax, 2000.0 * 18.6 / 100.0));
    }

    #[test]
    fn income_lines_gross_net_and_withheld() {
        let mut cto = op(
            Account::Cto,
            "US1",
            Kind::Dividend,
            at(2026, 5, 2),
            10.0,
            6.43,
        );
        cto.tax = 3.77;
        let mut pea_dividend = op(
            Account::Pea,
            "FR1",
            Kind::Dividend,
            at(2026, 6, 2),
            1.0,
            20.0,
        );
        pea_dividend.tax = 0.0;
        let mut interest = op(Account::Cto, "", Kind::Ignore, at(2026, 9, 1), 0.0, 0.08);
        interest.isin = None;
        interest.tr_type = INTEREST.to_owned();
        interest.tax = 0.03;
        let old = op(
            Account::Cto,
            "US1",
            Kind::Dividend,
            at(2025, 5, 2),
            10.0,
            5.0,
        );
        let lines = income(&[old, cto, pea_dividend, interest], 2026);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].label, DIVIDENDS_CTO);
        assert!(near(lines[0].gross, 10.20) && near(lines[0].withheld, 3.77));
        assert!(near(lines[0].net, 6.43));
        assert_eq!(lines[1].label, DIVIDENDS_PEA);
        assert!(near(lines[1].gross, 20.0) && near(lines[1].net, 20.0));
        assert_eq!(lines[2].label, INTERESTS);
        assert!(near(lines[2].gross, 0.08) && near(lines[2].net, 0.05));
        assert!(income(&[], 2026).is_empty());
    }

    #[test]
    fn what_if_taxes_only_a_positive_total() {
        let rates = Rates { ir: 12.8, ps: 17.2 };
        let held = [
            HeldLine {
                name: "A".into(),
                isin: "A".into(),
                qty: 10.0,
                value: 1500.0,
                pmp: 100.0,
            },
            HeldLine {
                name: "B".into(),
                isin: "B".into(),
                qty: 5.0,
                value: 400.0,
                pmp: 100.0,
            },
        ];
        let result = what_if(&held, rates);
        assert!(near(result.lines[0].latent, 500.0) && near(result.lines[0].tax, 150.0));
        assert!(near(result.lines[1].latent, -100.0) && near(result.lines[1].tax, 0.0));
        assert!(near(result.latent, 400.0) && near(result.tax, 120.0));
        let loss = what_if(&held[1..], rates);
        assert!(near(loss.latent, -100.0) && near(loss.tax, 0.0));
    }

    #[test]
    fn the_summary_sets_losses_off_and_deducts_what_was_withheld() {
        let rates = Rates { ir: 12.8, ps: 17.2 };
        let crypto = CryptoYear {
            rows: Vec::new(),
            proceeds: 0.0,
            gain: 0.0,
            exempt: false,
        };
        let lines = [
            IncomeLine {
                label: DIVIDENDS_CTO,
                gross: 100.0,
                withheld: 30.0,
                net: 70.0,
            },
            IncomeLine {
                label: INTERESTS,
                gross: 50.0,
                withheld: 0.0,
                net: 50.0,
            },
        ];
        let result = summary(300.0, 2, &crypto, &lines, 100.0, rates);
        // 200 of gains left, 100 of dividends, 50 of interest.
        assert!(near(result.base, 350.0));
        assert!(near(result.withheld, 30.0));
        assert!(near(result.tax_left, 350.0 * 0.30 - 30.0));
        // A negative result is not taxed and does not reduce the rest.
        let loss = summary(-300.0, 1, &crypto, &lines, 0.0, rates);
        assert!(near(loss.base, 150.0));
        // Exempt crypto counts for nothing.
        let exempt = CryptoYear {
            rows: Vec::new(),
            proceeds: 200.0,
            gain: 80.0,
            exempt: true,
        };
        let result = summary(0.0, 0, &exempt, &[], 0.0, rates);
        assert!(near(result.crypto_net, 0.0) && near(result.crypto_gain, 80.0));
        assert!(near(result.tax_left, 0.0));
    }

    #[test]
    fn default_rates_follow_the_year() {
        assert_eq!(Rates::default_for(2025), Rates { ir: 12.8, ps: 17.2 });
        assert_eq!(Rates::default_for(2026), Rates { ir: 12.8, ps: 18.6 });
        assert!(near(Rates::default_for(2026).total(), 31.4));
    }

    #[test]
    fn the_year_lists_only_years_with_an_operation() {
        let ops = [
            op(Account::Cto, "FR1", Kind::Buy, at(2024, 1, 5), 1.0, 10.0),
            op(Account::Pea, "", Kind::Ignore, at(2025, 1, 5), 0.0, 10.0),
            op(Account::Cto, "FR1", Kind::Sell, at(2026, 1, 5), 1.0, 12.0),
        ];
        assert_eq!(years_with_operations(&ops), [2024, 2026]);
    }
}
