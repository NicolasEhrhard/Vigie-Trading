//! Calls of the Bilan view (§ 7.10): `bilan_get` and `benchmark_curve`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use chrono::{Datelike, Months, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::State;

use crate::broker::model::AccountKind;
use crate::commands::{read_entries, Entry};
use crate::db::funds;
use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::bilan::{self, CurvePoint, DayGain, Group, MonthGain};
use crate::domain::classify::Kind;
use crate::domain::costs::{self, Costs};
use crate::domain::lookthrough::{self, Held, Inside};
use crate::domain::perf::{self, Holding, PeriodGain};
use crate::domain::positions::{position, Movement};
use crate::domain::risk::{self, Risk};
use crate::domain::stress;
use crate::domain::tax::Account;
use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::{fundamentals, YAHOO};
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::tr::models::{FundInfo, Instrument};
use crate::views::fiche::series_of;
use crate::views::fiscalite;

const ALL_ACCOUNTS: &str = "ALL";
const SCOPES: [&str; 4] = [ALL_ACCOUNTS, "PEA", "CTO", "CRYPTO"];
const NOT_IN_EUROS: &str = "Cet indice n'est pas coté en euros.";
const CRYPTO_LABEL: &str = "Crypto-monnaies";
const CRYPTO_SCOPE: &str = "CRYPTO";
/// The index of the world the portfolio is compared with (PLAN-4 § 5.7).
const WORLD: &str = "EUNL.DE";
/// The daily closes of the index are asked again this long after the last try.
const WORLD_RETRY: i64 = 3600;
static WORLD_TRIED: AtomicI64 = AtomicI64::new(0);

/// Key, label and Yahoo symbol of each index of comparison (§ 4.2).
pub(crate) const BENCHMARKS: [(&str, &str, &str); 3] = [
    ("MSCI_WORLD", "MSCI World", "EUNL.DE"),
    ("SP500", "S&P 500", "SXR8.DE"),
    ("CAC40", "CAC 40 (sans dividendes)", "^FCHI"),
];

#[derive(Serialize)]
pub struct TodayGain {
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pct: Option<f64>,
}

#[derive(Serialize)]
pub struct Allocation {
    pub(crate) account: Vec<Group>,
    pub(crate) kind: Vec<Group>,
    pub(crate) sector: Vec<Group>,
    pub(crate) country: Vec<Group>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionRow {
    isin: String,
    name: String,
    account: String,
    qty: f64,
    pru: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
    value: f64,
    /// No price is known: `value` is what was last paid.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unpriced: bool,
    weight_pct: f64,
    latent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    latent_pct: Option<f64>,
    dividends: f64,
    year_gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    sold_on: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
pub struct ExpectedMonth {
    /// 1 to 12.
    month: u32,
    amount: f64,
}

/// Dividends expected over the next twelve months (PLAN-4 § 5.5).
#[derive(Debug, Serialize)]
pub struct ExpectedDividends {
    total: f64,
    /// Twelve months, the current one first.
    months: Vec<ExpectedMonth>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanView {
    expected_dividends: ExpectedDividends,
    total: f64,
    total_is_close: bool,
    /// Lines held without a price, counted at what was last paid.
    #[serde(skip_serializing_if = "crate::commands::is_zero")]
    unpriced: usize,
    today: TodayGain,
    periods: Vec<PeriodGain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    irr: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    irr_note: Option<&'static str>,
    curve: Vec<CurvePoint>,
    years: Vec<i32>,
    days: Vec<DayGain>,
    months: Vec<MonthGain>,
    allocation: Allocation,
    /// What the funds hold, when at least one is held (PLAN-4 § 5.6).
    #[serde(skip_serializing_if = "Option::is_none")]
    inside: Option<Inside>,
    countries_estimated: Vec<String>,
    positions: Vec<PositionRow>,
    /// Absent below sixty days of history (PLAN-4 § 5.7).
    #[serde(skip_serializing_if = "Option::is_none")]
    risk: Option<Risk>,
    /// What it costs (PLAN-4 § 5.8).
    costs: Costs,
}

#[derive(Serialize)]
pub struct BenchmarkPoint {
    day: NaiveDate,
    value: f64,
}

#[derive(Serialize)]
pub struct BenchmarkCurve {
    label: &'static str,
    points: Vec<BenchmarkPoint>,
}

/// What the allocation needs to know about an instrument.
struct Meta {
    kind: String,
    /// Sector of a company among those common with the funds.
    common_sector: Option<&'static str>,
    country: Option<String>,
    /// Yahoo symbols, to find a company among the lines of the funds.
    symbols: Vec<String>,
    /// Content of a fund, when Yahoo gave it.
    fund: Option<lookthrough::FundContent>,
    /// Countries of a fund, when Trade Republic gave them.
    fund_countries: Option<Vec<(String, f64)>>,
    /// They are those of another fund of the same index.
    countries_estimated: bool,
}

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

fn check_scope(scope: &str) -> Result<(), AppError> {
    if SCOPES.contains(&scope) {
        Ok(())
    } else {
        Err(AppError::Invalid(format!("unknown scope: {scope}")))
    }
}

fn account_label(kind: &str) -> &'static str {
    match kind {
        "PEA" => "PEA",
        "CTO" => "CTO",
        _ => "Crypto",
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "STOCK" => "Actions",
        "ETF" => "ETF et fonds",
        "CRYPTO" => CRYPTO_LABEL,
        _ => bilan::OTHERS,
    }
}

fn allocation(entries: &[Entry], metas: &HashMap<String, Meta>, prices: &PriceBoard) -> Allocation {
    let held: Vec<(&Entry, f64, &Meta)> = entries
        .iter()
        .filter(|entry| entry.qty > 0.0)
        .filter_map(|entry| Some((entry, entry.value(prices), metas.get(&entry.isin)?)))
        .collect();
    let by = |label: &dyn Fn(&Entry, &Meta) -> String| {
        bilan::group(
            held.iter()
                .map(|(entry, value, meta)| (label(entry, meta), *value))
                .collect(),
        )
    };
    let country = held
        .iter()
        .map(|(entry, value, meta)| lookthrough::Placed {
            name: entry.name.clone(),
            kind: meta.kind.clone(),
            value: *value,
            country: meta.country.clone(),
            fund: meta.fund.clone(),
            fund_countries: meta.fund_countries.clone(),
        })
        .collect::<Vec<_>>();
    Allocation {
        account: by(&|entry, _| account_label(&entry.account_kind).to_owned()),
        kind: by(&|_, meta| kind_label(&meta.kind).to_owned()),
        sector: lookthrough::real_sectors(&by_instrument(entries, metas, prices)),
        country: lookthrough::countries(&country),
    }
}

/// What is held, one line per instrument whatever the number of accounts.
fn by_instrument(
    entries: &[Entry],
    metas: &HashMap<String, Meta>,
    prices: &PriceBoard,
) -> Vec<Held> {
    let mut held: BTreeMap<&str, Held> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        let Some(meta) = metas.get(&entry.isin) else {
            continue;
        };
        held.entry(&entry.isin)
            .or_insert_with(|| Held {
                isin: entry.isin.clone(),
                name: entry.name.clone(),
                kind: meta.kind.clone(),
                value: 0.0,
                sector: meta.common_sector,
                symbols: meta.symbols.clone(),
                fund: meta.fund.clone(),
            })
            .value += entry.value(prices);
    }
    held.into_values().collect()
}

/// Names of the funds held whose countries are those of another fund of the same index.
fn estimated_countries(entries: &[Entry], metas: &HashMap<String, Meta>) -> Vec<String> {
    let names: BTreeSet<&str> = entries
        .iter()
        .filter(|entry| entry.qty > 0.0)
        .filter(|entry| {
            metas
                .get(&entry.isin)
                .is_some_and(|meta| meta.countries_estimated)
        })
        .map(|entry| entry.name.as_str())
        .collect();
    names.into_iter().map(str::to_owned).collect()
}

/// One line per instrument and type of account held now or traded during `year` (h).
fn position_rows(
    entries: &[Entry],
    prices: &PriceBoard,
    year: i32,
    today: NaiveDate,
    now: i64,
    total: f64,
) -> Vec<PositionRow> {
    let mut groups: BTreeMap<(&str, &str), Vec<&Entry>> = BTreeMap::new();
    for entry in entries {
        groups
            .entry((&entry.isin, &entry.account_kind))
            .or_default()
            .push(entry);
    }
    let in_year =
        |movement: &Movement| bilan::paris_day(movement.ts).is_some_and(|day| day.year() == year);
    let mut rows: Vec<PositionRow> = groups
        .into_iter()
        .filter(|(_, group)| {
            group.iter().any(|entry| entry.qty > 0.0)
                || group
                    .iter()
                    .any(|entry| entry.holding.movements.iter().any(in_year))
        })
        .map(|((isin, account), group)| {
            let qty: f64 = group.iter().map(|entry| entry.qty).sum();
            let value: f64 = group.iter().map(|entry| entry.value(prices)).sum();
            let cost: f64 = group.iter().map(|entry| entry.cost()).sum();
            let holdings: Vec<Holding> = group.iter().map(|entry| entry.holding.clone()).collect();
            let trading = perf::trading_days(&holdings);
            let first = NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or(today);
            let last = NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(today);
            let year_gain = bilan::range_gain(&holdings, &trading, first, last, today, now, value);
            let sold_on = (qty == 0.0)
                .then(|| {
                    holdings
                        .iter()
                        .flat_map(|holding| &holding.movements)
                        .filter(|movement| movement.kind == Kind::Sell)
                        .map(|movement| movement.ts)
                        .max()
                        .and_then(bilan::paris_day)
                })
                .flatten();
            PositionRow {
                isin: isin.to_owned(),
                name: group[0].name.clone(),
                account: account.to_owned(),
                qty,
                pru: if qty > 0.0 { cost / qty } else { 0.0 },
                price: group[0].price(prices).map(|(price, _)| price),
                value,
                unpriced: group.iter().any(|entry| entry.unpriced),
                weight_pct: if total > 0.0 {
                    value / total * 100.0
                } else {
                    0.0
                },
                latent: value - cost,
                latent_pct: (cost > 0.0).then(|| (value / cost - 1.0) * 100.0),
                dividends: holdings
                    .iter()
                    .map(|holding| position(&holding.movements).dividends)
                    .sum(),
                year_gain: year_gain.gain,
                sold_on,
            }
        })
        .collect();
    // Sold lines last, each part from the best gain of the year to the worst.
    rows.sort_by(|a, b| {
        a.sold_on
            .is_some()
            .cmp(&b.sold_on.is_some())
            .then(b.year_gain.total_cmp(&a.year_gain))
    });
    rows
}

/// For each line held: the dividends per share received over the last twelve months, applied
/// to the quantity held now, each expected in the same month.
fn expected_dividends(entries: &[Entry], today: NaiveDate) -> ExpectedDividends {
    let since = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let mut by_month = [0.0; 12];
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        let movements = &entry.holding.movements;
        for dividend in movements.iter().filter(|m| m.kind == Kind::Dividend) {
            let Some(day) = bilan::paris_day(dividend.ts) else {
                continue;
            };
            if day <= since || day > today {
                continue;
            }
            // The quantity held on the day the dividend came.
            let held = position(movements.iter().take_while(|m| m.ts <= dividend.ts)).qty;
            if held > 0.0 {
                by_month[day.month0() as usize] += dividend.amount / held * entry.qty;
            }
        }
    }
    let months: Vec<ExpectedMonth> = (0..12)
        .map(|ahead| {
            let index = (today.month0() + ahead) % 12;
            ExpectedMonth {
                month: index + 1,
                amount: by_month[index as usize],
            }
        })
        .collect();
    ExpectedDividends {
        total: by_month.iter().sum(),
        months,
    }
}

/// What the allocation needs to know of the instruments held.
fn read_metas(
    conn: &rusqlite::Connection,
    entries: &[Entry],
) -> Result<HashMap<String, Meta>, AppError> {
    let mut metas = HashMap::new();
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        if metas.contains_key(&entry.isin) {
            continue;
        }
        let kind = repo::instrument_get(conn, &entry.isin)?
            .map_or_else(|| "OTHER".to_owned(), |instrument| instrument.kind);
        let symbols = repo::sources(conn, &entry.isin)?
            .into_iter()
            .filter(|source| source.source == YAHOO)
            .map(|source| source.symbol)
            .collect();
        let fund = if kind == "ETF" {
            repo::market_document(conn, &entry.isin, YAHOO, fundamentals::FUND)?
                .and_then(|(_, json, _)| lookthrough::fund_content(&json))
        } else {
            None
        };
        // What Yahoo says of the company itself, else what Trade Republic does.
        let own = if kind == "STOCK" {
            repo::market_document(conn, &entry.isin, YAHOO, fundamentals::EARNINGS)?
                .and_then(|(_, json, _)| lookthrough::company_sector(&json))
        } else {
            None
        };
        let common_sector = match own {
            Some(label) => Some(label),
            None => repo::tag_ids(conn, &entry.isin, "sector")?
                .iter()
                .find_map(|id| lookthrough::tr_sector(id)),
        };
        let details = if kind == "ETF" {
            repo::fund_details(conn, &entry.isin)?
        } else {
            None
        };
        let mut fund_countries = details
            .as_ref()
            .and_then(|(json, _)| lookthrough::fund_countries(json));
        let mut countries_estimated = false;
        if fund_countries.is_none() {
            let reference = details
                .as_ref()
                .and_then(|(json, _)| lookthrough::reference_fund(json));
            if let Some(reference) = reference {
                fund_countries = repo::fund_details(conn, reference)?
                    .and_then(|(json, _)| lookthrough::fund_countries(&json));
                countries_estimated = fund_countries.is_some();
            }
        }
        metas.insert(
            entry.isin.clone(),
            Meta {
                common_sector,
                country: repo::tag_name(conn, &entry.isin, "country")?,
                symbols,
                fund,
                fund_countries,
                countries_estimated,
                kind,
            },
        );
    }
    Ok(metas)
}

/// The daily closes the risk is measured with.
#[derive(Default)]
struct Quotes {
    index: BTreeMap<NaiveDate, f64>,
    /// By ISIN: the closes of the chosen exchange.
    lines: HashMap<String, BTreeMap<NaiveDate, f64>>,
}

/// What the view reads besides the operations.
pub(crate) struct Known {
    metas: HashMap<String, Meta>,
    quotes: Quotes,
    spending: Spending,
}

/// What the costs are counted with.
struct Spending {
    /// Fees and withheld taxes of the accounts of the scope.
    charges: Vec<costs::Charge>,
    /// Tax left to pay of each calendar year.
    taxes: BTreeMap<i32, f64>,
    /// The funds held now or before, by ISIN, with their yearly fees when known.
    funds: HashMap<String, Option<f64>>,
}

fn read_known(
    conn: &rusqlite::Connection,
    whose: &Whose,
    entries: &[Entry],
    scope: &str,
    today: NaiveDate,
) -> Result<Known, AppError> {
    let metas = read_metas(conn, entries)?;
    let quotes = read_quotes(conn, &metas, today)?;
    let spending = read_spending(conn, whose, entries, scope, today)?;
    Ok(Known {
        metas,
        quotes,
        spending,
    })
}

fn read_spending(
    conn: &rusqlite::Connection,
    whose: &Whose,
    entries: &[Entry],
    scope: &str,
    today: NaiveDate,
) -> Result<Spending, AppError> {
    let all = scope == ALL_ACCOUNTS;
    let charges = repo::charges(conn, whose)?
        .into_iter()
        .filter(|(account, _)| all || account == scope)
        .map(|(_, charge)| charge)
        .collect();
    let account = if all {
        None
    } else {
        let kind = AccountKind::of(scope)
            .ok_or_else(|| AppError::Invalid(format!("Compte inconnu : {scope}")))?;
        Some(Account::from_kind(kind))
    };
    let mut funds = HashMap::new();
    for entry in entries {
        if funds.contains_key(&entry.isin)
            || repo::instrument_get(conn, &entry.isin)?.is_none_or(|row| row.kind != "ETF")
        {
            continue;
        }
        let ter = fund_info(conn, &entry.isin)?.and_then(|info| info.ter);
        funds.insert(entry.isin.clone(), ter);
    }
    Ok(Spending {
        charges,
        taxes: fiscalite::taxes_left(conn, whose, account, today)?,
        funds,
    })
}

/// What Trade Republic says about a fund.
fn fund_info(conn: &rusqlite::Connection, isin: &str) -> Result<Option<FundInfo>, AppError> {
    Ok(repo::document_get(conn, isin, "instrument")?
        .and_then(|(json, _)| serde_json::from_str::<Instrument>(&json).ok())
        .and_then(|instrument| instrument.fund_info))
}

/// The close of each Paris day of a series from `from`.
fn daily_closes(
    conn: &rusqlite::Connection,
    source: &str,
    symbol: &str,
    from: i64,
) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
    Ok(
        repo::candle_closes(conn, source, symbol, Interval::D1.as_str(), from)?
            .into_iter()
            .filter_map(|(ts, close)| Some((bilan::paris_day(ts)?, close)))
            .collect(),
    )
}

fn read_quotes(
    conn: &rusqlite::Connection,
    metas: &HashMap<String, Meta>,
    today: NaiveDate,
) -> Result<Quotes, AppError> {
    // A few days more than a year, for the first return.
    let since = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let from = perf::end_of_day(since) - 86_400;
    let mut quotes = Quotes {
        index: daily_closes(conn, YAHOO, WORLD, i64::MIN)?,
        lines: HashMap::new(),
    };
    for isin in metas.keys() {
        let closes = match series_of(conn, isin)? {
            Some(series) => daily_closes(conn, &series.source, &series.symbol, from)?,
            None => BTreeMap::new(),
        };
        quotes.lines.insert(isin.clone(), closes);
    }
    Ok(quotes)
}

/// The risk of the scope, from the closed days of its curve.
fn measure_risk(
    entries: &[Entry],
    known: &Known,
    curve: &[CurvePoint],
    scope: &str,
    prices: &PriceBoard,
    today: NaiveDate,
) -> Option<Risk> {
    let crypto = scope == CRYPTO_SCOPE;
    // Away from the crypto account a year has its trading days only: what moved over a
    // week-end counts with the Monday.
    let points: Vec<(NaiveDate, f64)> = curve
        .iter()
        .filter(|point| point.day < today)
        .filter(|point| crypto || point.day.weekday().number_from_monday() <= 5)
        .map(|point| (point.day, point.value))
        .collect();
    let flows: Vec<(i64, f64)> = entries
        .iter()
        .flat_map(|entry| &entry.holding.movements)
        .filter_map(|movement| match movement.kind {
            Kind::Buy => Some((movement.ts, movement.amount)),
            Kind::Sell | Kind::Dividend => Some((movement.ts, -movement.amount)),
            Kind::Ignore => None,
        })
        .collect();
    let mut lines: BTreeMap<&str, risk::LineInput> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.qty > 0.0) {
        lines
            .entry(&entry.isin)
            .or_insert_with(|| {
                let closes = known
                    .quotes
                    .lines
                    .get(&entry.isin)
                    .cloned()
                    .unwrap_or_default();
                risk::LineInput {
                    isin: entry.isin.clone(),
                    name: entry.name.clone(),
                    value: 0.0,
                    crypto: known
                        .metas
                        .get(&entry.isin)
                        .is_some_and(|meta| meta.kind == "CRYPTO"),
                    closes,
                }
            })
            .value += entry.value(prices);
    }
    risk::measure(risk::Input {
        points: &points,
        flows: &flows,
        index: &known.quotes.index,
        lines: lines.into_values().collect(),
        days_per_year: if crypto {
            risk::CRYPTO_YEAR
        } else {
            risk::MARKET_YEAR
        },
        today,
    })
}

/// What the accounts of the scope cost, the year shown and since the first operation.
fn measure_costs(
    entries: &[Entry],
    known: &Known,
    prices: &PriceBoard,
    year: i32,
    gain: f64,
    today: NaiveDate,
) -> Costs {
    let mut funds: BTreeMap<&str, costs::Fund> = BTreeMap::new();
    for entry in entries {
        let Some(ter) = known.spending.funds.get(&entry.isin) else {
            continue;
        };
        let fund = funds.entry(&entry.isin).or_default();
        fund.ter = *ter;
        fund.holdings.push(entry.holding.clone());
        fund.value += entry.value(prices);
    }
    costs::measure(costs::Input {
        year,
        today,
        charges: &known.spending.charges,
        funds: &funds.into_values().collect::<Vec<_>>(),
        taxes: &known.spending.taxes,
        gain,
    })
}

/// The lines held in `scope`, once per instrument, as the stress tests cut them.
pub(crate) async fn stress_positions(
    state: &AppState,
    whose: &Whose,
    scope: &str,
) -> Result<Vec<stress::Position>, AppError> {
    stress_positions_at(&state.db, whose, &state.prices, scope, today()).await
}

pub(crate) async fn stress_positions_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    today: NaiveDate,
) -> Result<Vec<stress::Position>, AppError> {
    check_scope(scope)?;
    let (wanted, whose) = (scope.to_owned(), whose.clone());
    let (entries, metas) = db
        .call(move |conn| {
            let mut entries = read_entries(conn, &whose)?;
            if wanted != ALL_ACCOUNTS {
                entries.retain(|entry| entry.account_kind == wanted);
            }
            entries.retain(|entry| entry.qty > 0.0);
            let metas = read_metas(conn, &entries)?;
            let day = today;
            let mut positions: BTreeMap<String, Option<stress::Composition>> = BTreeMap::new();
            for entry in &entries {
                positions.insert(entry.isin.clone(), funds::at(conn, &entry.isin, day)?);
            }
            Ok((entries, (metas, positions)))
        })
        .await?;
    let (metas, mut compositions) = metas;
    let mut found: BTreeMap<String, stress::Position> = BTreeMap::new();
    for entry in &entries {
        let value = entry.price(prices).map(|(price, _)| price * entry.qty);
        if let Some(position) = found.get_mut(&entry.isin) {
            position.value = position.value.zip(value).map(|(a, b)| a + b);
            continue;
        }
        let meta = metas.get(&entry.isin);
        let fund = meta.and_then(|meta| meta.fund.as_ref());
        let metal = meta.is_some_and(|meta| meta.kind == "ETF")
            && lookthrough::is_metal_fund(&entry.name, fund);
        let class = match meta.map(|meta| meta.kind.as_str()) {
            Some("STOCK") => stress::Class::Stock,
            Some("ETF") if !metal => stress::Class::Fund,
            Some("CRYPTO") => stress::Class::Crypto,
            _ => stress::Class::Other,
        };
        let sector = if metal {
            Some(lookthrough::METALS.to_owned())
        } else {
            meta.and_then(|meta| meta.common_sector).map(str::to_owned)
        };
        let fund_sectors = fund.map_or_else(Vec::new, |fund| {
            let sum: f64 = fund.sectors.iter().map(|(_, weight)| weight).sum();
            let shares = fund.stock_share.unwrap_or(1.0).clamp(0.0, 1.0);
            fund.sectors
                .iter()
                .filter(|_| sum > 0.0)
                .map(|(label, weight)| ((*label).to_owned(), weight / sum * shares))
                .collect()
        });
        let name = entry.name.to_lowercase();
        found.insert(
            entry.isin.clone(),
            stress::Position {
                isin: entry.isin.clone(),
                name: entry.name.clone(),
                class,
                value,
                sector,
                composition: compositions.remove(&entry.isin).flatten(),
                fund_sectors,
                synthetic: class == stress::Class::Fund
                    && (name.contains("swap") || name.contains("synth")),
            },
        );
    }
    Ok(found.into_values().collect())
}

/// Everything the view shows for one scope and one calendar year.
fn build(
    mut entries: Vec<Entry>,
    known: &Known,
    scope: &str,
    year: i32,
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> BilanView {
    if scope != ALL_ACCOUNTS {
        entries.retain(|entry| entry.account_kind == scope);
    }
    let total: f64 = entries.iter().map(|entry| entry.value(prices)).sum();
    let total_is_close = entries
        .iter()
        .filter(|entry| entry.qty > 0.0)
        .any(|entry| entry.price(prices).is_none_or(|(_, is_close)| is_close));
    let holdings: Vec<Holding> = entries.iter().map(|entry| entry.holding.clone()).collect();

    let periods = perf::periods(&holdings, today, now, total);
    let today_gain = TodayGain {
        gain: periods[0].gain,
        pct: periods[0].pct,
    };
    let annual = bilan::annual_return(&holdings, now, total);
    let years: Vec<i32> = holdings
        .iter()
        .flat_map(|holding| &holding.movements)
        .filter_map(|movement| Some(bilan::paris_day(movement.ts)?.year()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let curve = bilan::curve(&holdings, today, total);
    let risk = measure_risk(&entries, known, &curve, scope, prices, today);
    let metas = &known.metas;
    // The last period is the one since the first operation.
    let gain = periods.last().map_or(0.0, |period| period.gain);
    let costs = measure_costs(&entries, known, prices, year, gain, today);

    BilanView {
        risk,
        costs,
        expected_dividends: expected_dividends(&entries, today),
        total,
        total_is_close,
        unpriced: crate::commands::unpriced(&entries),
        today: today_gain,
        periods,
        irr: annual.rate,
        irr_note: annual.note,
        curve,
        years,
        days: bilan::day_gains(&holdings, year, today, now, total),
        months: bilan::month_gains(&holdings, year, today, now, total),
        allocation: allocation(&entries, metas, prices),
        inside: lookthrough::inside(&by_instrument(&entries, metas, prices)),
        countries_estimated: estimated_countries(&entries, metas),
        positions: position_rows(&entries, prices, year, today, now, total),
    }
}

// ---- For the views of step 6 (PLAN-6) ----

/// Whether an account kind belongs to a scope: `ALL`, one kind, or kinds joined by commas.
pub(crate) fn in_scope(scope: &str, kind: &str) -> bool {
    scope == ALL_ACCOUNTS || scope.split(',').any(|part| part == kind)
}

/// A scope of the Bilan, or kinds of accounts joined by commas, each once.
pub(crate) fn check_scope_set(scope: &str) -> Result<(), AppError> {
    if SCOPES.contains(&scope) {
        return Ok(());
    }
    let parts: Vec<&str> = scope.split(',').collect();
    let mut seen = BTreeSet::new();
    if parts.len() > 1
        && parts
            .iter()
            .all(|part| SCOPES[1..].contains(part) && seen.insert(*part))
    {
        Ok(())
    } else {
        Err(AppError::Invalid(format!("unknown scope: {scope}")))
    }
}

/// Every entry and what the views know of them, for any scope.
pub(crate) fn read_everything(
    conn: &mut rusqlite::Connection,
    whose: &Whose,
    today: NaiveDate,
) -> Result<(Vec<Entry>, Known), AppError> {
    let entries = read_entries(conn, whose)?;
    let known = read_known(conn, whose, &entries, ALL_ACCOUNTS, today)?;
    Ok((entries, known))
}

/// A fund held, once per account.
pub(crate) struct FundLine {
    pub(crate) isin: String,
    pub(crate) name: String,
    pub(crate) account: String,
    /// Yearly fees, in percent, when Trade Republic gives them.
    pub(crate) ter: Option<f64>,
    pub(crate) value: f64,
    /// Value less the cost of the shares held.
    pub(crate) latent: f64,
}

pub(crate) fn fund_lines(
    entries: &[Entry],
    known: &Known,
    prices: &PriceBoard,
    scope: &str,
) -> Vec<FundLine> {
    entries
        .iter()
        .filter(|entry| entry.qty > 0.0 && in_scope(scope, &entry.account_kind))
        .filter_map(|entry| {
            let ter = known.spending.funds.get(&entry.isin)?;
            let value = entry.value(prices);
            Some(FundLine {
                isin: entry.isin.clone(),
                name: entry.name.clone(),
                account: entry.account_kind.clone(),
                ter: *ter,
                value,
                latent: value - entry.cost(),
            })
        })
        .collect()
}

/// The allocation of a scope, as the Bilan shows it.
pub(crate) fn scope_allocation(
    entries: &[Entry],
    known: &Known,
    prices: &PriceBoard,
    scope: &str,
) -> Allocation {
    let kept: Vec<&Entry> = entries
        .iter()
        .filter(|entry| in_scope(scope, &entry.account_kind))
        .collect();
    let held: Vec<Entry> = kept
        .into_iter()
        .map(|entry| Entry {
            account_kind: entry.account_kind.clone(),
            connection_id: entry.connection_id.clone(),
            isin: entry.isin.clone(),
            name: entry.name.clone(),
            qty: entry.qty,
            unpriced: entry.unpriced,
            // Only the last close serves, when no live price is known.
            holding: Holding {
                movements: Vec::new(),
                closes: entry
                    .holding
                    .closes
                    .iter()
                    .next_back()
                    .map(|(day, close)| (*day, *close))
                    .into_iter()
                    .collect(),
            },
        })
        .collect();
    allocation(&held, &known.metas, prices)
}

/// The labels of the allocation that tell what could not be spread.
pub(crate) const NOT_SPREAD: [&str; 3] = [
    "ETF (sans détail)",
    "ETF (pays non communiqués)",
    "Non classé",
];

/// The value and the money put in of a scope, day by day, with its total now.
pub(crate) fn scope_curve(
    entries: &[Entry],
    prices: &PriceBoard,
    scope: &str,
    today: NaiveDate,
) -> (Vec<CurvePoint>, f64, Vec<Holding>) {
    let kept: Vec<&Entry> = entries
        .iter()
        .filter(|entry| in_scope(scope, &entry.account_kind))
        .collect();
    let total: f64 = kept.iter().map(|entry| entry.value(prices)).sum();
    let holdings: Vec<Holding> = kept.iter().map(|entry| entry.holding.clone()).collect();
    (bilan::curve(&holdings, today, total), total, holdings)
}

#[tauri::command]
pub async fn bilan_get(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    year: i32,
) -> Result<BilanView, AppError> {
    let whose = Whose::Of(connection);
    check_scope(&scope)?;
    let now = Utc::now().timestamp();
    // For the next time: the view never waits for the network. A failure is recorded.
    if now - WORLD_TRIED.load(Ordering::Relaxed) >= WORLD_RETRY {
        WORLD_TRIED.store(now, Ordering::Relaxed);
        let market = Arc::clone(&state.market);
        tauri::async_runtime::spawn(async move {
            let _ = market.refresh(YAHOO, WORLD, Interval::D1, false).await;
        });
    }
    bilan_at(
        &state.db,
        &whose,
        &state.prices,
        &scope,
        year,
        today(),
        Utc::now().timestamp(),
    )
    .await
}

/// The view, from what is stored and the prices known: no network, no clock.
pub(crate) async fn bilan_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    year: i32,
    today: NaiveDate,
    now: i64,
) -> Result<BilanView, AppError> {
    check_scope(scope)?;
    let (wanted, whose) = (scope.to_owned(), whose.clone());
    let (entries, known) = db
        .call(move |conn| {
            let entries = read_entries(conn, &whose)?;
            let known = read_known(conn, &whose, &entries, &wanted, today)?;
            Ok((entries, known))
        })
        .await?;
    Ok(build(entries, &known, scope, year, prices, today, now))
}

/// The name and the daily closes of an index quoted in euros, refreshed when the source answers.
pub(crate) async fn index_candles(
    state: &AppState,
    key: &str,
) -> Result<(&'static str, Vec<Candle>), AppError> {
    let (_, label, symbol) = BENCHMARKS
        .iter()
        .find(|(name, _, _)| *name == key)
        .copied()
        .ok_or_else(|| AppError::Invalid(format!("unknown index: {key}")))?;

    // A failure is recorded by the request; an older cache can still answer.
    let refreshed = state
        .market
        .refresh(YAHOO, symbol, Interval::D1, false)
        .await;
    let candles = state.market.cached(YAHOO, symbol, Interval::D1).await?;
    if candles.is_empty() {
        return Err(refreshed.err().unwrap_or_else(|| {
            AppError::Invalid("Aucun cours n'a été trouvé pour cet indice.".into())
        }));
    }
    let currency = state
        .db
        .call(move |conn| repo::source_currency(conn, YAHOO, symbol))
        .await?;
    if currency.is_some_and(|currency| currency != "EUR") {
        state
            .errors
            .record_error(YAHOO, "benchmark", &format!("{symbol} : {NOT_IN_EUROS}"))
            .await;
        return Err(AppError::Invalid(NOT_IN_EUROS.into()));
    }

    Ok((label, candles))
}

/// What the money put into `scope` would be worth on an index quoted in euros.
#[tauri::command]
pub async fn benchmark_curve(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    key: String,
) -> Result<BenchmarkCurve, AppError> {
    let whose = Whose::Of(connection);
    check_scope(&scope)?;
    let (label, candles) = index_candles(&state, &key).await?;
    benchmark_at(&state.db, &whose, &scope, label, &candles, today()).await
}

/// The money put into `scope`, had it followed the closes of `candles`.
pub(crate) async fn benchmark_at(
    db: &Db,
    whose: &Whose,
    scope: &str,
    label: &'static str,
    candles: &[Candle],
    today: NaiveDate,
) -> Result<BenchmarkCurve, AppError> {
    let mut entries = db
        .call({
            let whose = whose.clone();
            move |conn| read_entries(conn, &whose)
        })
        .await?;
    if scope != ALL_ACCOUNTS {
        entries.retain(|entry| entry.account_kind == scope);
    }
    let holdings: Vec<Holding> = entries.into_iter().map(|entry| entry.holding).collect();
    let mut operations: Vec<Movement> = holdings
        .iter()
        .flat_map(|holding| &holding.movements)
        .filter(|movement| matches!(movement.kind, Kind::Buy | Kind::Sell))
        .copied()
        .collect();
    operations.sort_by_key(|movement| movement.ts);
    let closes: BTreeMap<NaiveDate, f64> = candles
        .iter()
        .filter_map(|candle| Some((bilan::paris_day(candle.t)?, candle.c)))
        .collect();
    let days = bilan::curve_days(&holdings, today);
    Ok(BenchmarkCurve {
        label,
        points: bilan::benchmark(&operations, &days, &closes)
            .into_iter()
            .map(|(day, value)| BenchmarkPoint { day, value })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::model::BrokerOperation;
    use crate::db::Db;

    const ISIN: &str = "FR0000120271";

    fn operation(id: &str, account: &str, ts: i64, kind: Kind, tr_type: &str) -> BrokerOperation {
        BrokerOperation {
            quantity: Some(10.0),
            amount: 1000.0,
            ..BrokerOperation::sample(id, account, ts, kind, tr_type).on(Some(ISIN))
        }
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 2, 12).unwrap()
    }

    /// A PEA and a CTO that both bought the instrument; the CTO sold it, the PEA got a dividend.
    async fn database() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let day = |month, number| NaiveDate::from_ymd_opt(2026, month, number).unwrap();
            let bought = perf::end_of_day(day(1, 12)) - 3600;
            let sold = perf::end_of_day(day(2, 10)) - 3600;
            let operations = [
                operation("1", "PEA1", bought, Kind::Buy, "BUY"),
                operation("2", "CTO1", bought, Kind::Buy, "BUY"),
                operation("3", "CTO1", sold, Kind::Sell, "SELL"),
                operation("4", "PEA1", sold, Kind::Dividend, "DIVIDEND"),
            ];
            let closes: Vec<(String, f64)> = [
                ("2026-01-12", 100.0),
                ("2026-01-13", 101.0),
                ("2026-02-10", 110.0),
                ("2026-02-11", 112.0),
            ]
            .into_iter()
            .map(|(day, close)| (day.to_owned(), close))
            .collect();
            let tags = [(
                "sector".to_owned(),
                "oil".to_owned(),
                "Pétrole & Gaz".to_owned(),
            )];
            repo::account_upsert(conn, "PEA1", "PEA", "PEA")?;
            repo::account_upsert(conn, "CTO1", "CTO", "CTO")?;
            repo::instrument_seed(conn, ISIN, "TotalEnergies", "STOCK")?;
            repo::tags_replace(conn, ISIN, &tags)?;
            repo::transactions_upsert(conn, &operations)?;
            repo::closes_upsert(conn, ISIN, &closes)?;
            repo::positions_replace(
                conn,
                &["PEA1".to_owned(), "CTO1".to_owned()],
                &[("PEA1".to_owned(), ISIN.to_owned(), 10.0)],
                1,
            )
        })
        .await
        .unwrap();
        db
    }

    async fn views(db: &Db, scope: &str) -> BilanView {
        let wanted = scope.to_owned();
        let (entries, known) = db
            .call(move |conn| {
                let entries = read_entries(conn, &repo::Whose::Every)?;
                let known = read_known(conn, &Whose::Every, &entries, &wanted, today())?;
                Ok((entries, known))
            })
            .await
            .unwrap();
        let prices = PriceBoard::default();
        build(
            entries,
            &known,
            scope,
            2026,
            &prices,
            today(),
            perf::end_of_day(today()),
        )
    }

    #[tokio::test]
    async fn answers_for_every_scope() {
        let db = database().await;
        for scope in SCOPES {
            let view = views(&db, scope).await;
            assert_eq!(view.periods.len(), 6, "{scope}");
            // The Crypto account holds nothing in this example.
            if scope == "CRYPTO" {
                assert!(view.years.is_empty() && view.curve.is_empty());
                continue;
            }
            assert_eq!(view.years, [2026], "{scope}");
            assert_eq!(view.curve.last().unwrap().day, today(), "{scope}");
            let held = scope == ALL_ACCOUNTS || scope == "PEA";
            assert_eq!(view.allocation.account.len(), usize::from(held), "{scope}");
            if held {
                assert_eq!(view.allocation.sector[0].label, "Énergie");
                assert_eq!(view.allocation.kind[0].label, "Actions");
                // 10 shares at the last close of 112.
                assert!((view.total - 1120.0).abs() < 1e-6, "{scope}");
            }
            // No fund is held: nothing to open.
            assert!(view.inside.is_none(), "{scope}");
        }
    }

    #[tokio::test]
    async fn sold_lines_come_last_with_their_day() {
        let db = database().await;
        let view = views(&db, ALL_ACCOUNTS).await;
        let accounts: Vec<&str> = view
            .positions
            .iter()
            .map(|row| row.account.as_str())
            .collect();
        assert_eq!(accounts, ["PEA", "CTO"]);
        assert_eq!(view.positions[0].sold_on, None);
        assert_eq!(
            view.positions[1].sold_on,
            NaiveDate::from_ymd_opt(2026, 2, 10)
        );
        assert!((view.positions[0].dividends - 1000.0).abs() < 1e-6);
    }

    /// Two funds that follow the world, and a share both hold.
    async fn with_funds(day: NaiveDate) -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(move |conn| {
            let bought = perf::end_of_day(day) - 3600;
            repo::account_upsert(conn, "PEA1", "PEA", "PEA")?;
            let lines = [
                ("US0378331005", "Apple", "STOCK", 200.0, "AAPL"),
                ("FR0000120271", "TotalEnergies", "STOCK", 60.0, "TTE.PA"),
                ("IE00B4L5Y983", "Fonds Monde A", "ETF", 300.0, "EUNL.DE"),
                ("IE00B5BMR087", "Fonds Monde B", "ETF", 200.0, "SXR8.DE"),
            ];
            for (isin, name, kind, close, symbol) in lines {
                repo::instrument_seed(conn, isin, name, kind)?;
                let buy = operation(isin, "PEA1", bought, Kind::Buy, "BUY").on(Some(isin));
                repo::transactions_upsert(conn, &[buy])?;
                repo::closes_upsert(conn, isin, &[("2026-02-11".to_owned(), close)])?;
                repo::sources_replace(
                    conn,
                    isin,
                    &[repo::SourceRow {
                        source: YAHOO.into(),
                        symbol: symbol.into(),
                        exch_code: None,
                        label: symbol.into(),
                        currency: None,
                        rank: 0,
                    }],
                )?;
            }
            for (symbol, json) in [
                (
                    "EUNL.DE",
                    include_str!("../../../docs/yahoo-samples/quoteSummary-EUNL.DE.json"),
                ),
                (
                    "SXR8.DE",
                    include_str!("../../../docs/yahoo-samples/quoteSummary-SXR8.DE.json"),
                ),
            ] {
                repo::market_document_save(conn, YAHOO, symbol, fundamentals::FUND, json, 1)?;
            }
            let tag = [("sector".to_owned(), "oil".to_owned(), "Pétrole".to_owned())];
            repo::tags_replace(conn, "FR0000120271", &tag)?;
            let held: Vec<(String, String, f64)> = lines
                .iter()
                .map(|line| ("PEA1".to_owned(), line.0.to_owned(), 10.0))
                .collect();
            repo::positions_replace(conn, &["PEA1".to_owned()], &held, 1)
        })
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn opens_the_funds_held() {
        let db = with_funds(NaiveDate::from_ymd_opt(2026, 1, 12).unwrap()).await;
        let view = views(&db, ALL_ACCOUNTS).await;
        let inside = view.inside.as_ref().unwrap();
        let apple = &inside.companies[0];
        assert_eq!(apple.name, "Apple");
        // In direct, and in both funds.
        assert_eq!(apple.lines, Some(3));
        assert!((apple.direct - 2000.0).abs() < 1e-6);
        assert!(apple.via_funds > 0.0);
        let sectors = &view.allocation.sector;
        assert!(sectors.iter().any(|group| group.label == "Énergie"));
        let sum: f64 = sectors.iter().map(|group| group.value).sum();
        assert!((sum - view.total).abs() < 1e-6, "{sum} {}", view.total);
    }

    #[tokio::test]
    async fn measures_the_risk_of_what_is_held() {
        let first = NaiveDate::from_ymd_opt(2025, 3, 3).unwrap();
        let db = with_funds(first).await;
        db.call(move |conn| {
            let days: Vec<NaiveDate> = first
                .iter_days()
                .take_while(|day| *day < today())
                .filter(|day| day.weekday().number_from_monday() <= 5)
                .collect();
            // The market, and how much each line follows it.
            let market = |k: usize| 0.009 * (k as f64 * 2.3).sin() + 0.0004;
            let lines = [
                (Some("US0378331005"), "AAPL", 200.0, 1.4),
                (Some("FR0000120271"), "TTE.PA", 60.0, -0.2),
                (Some("IE00B4L5Y983"), "EUNL.DE", 300.0, 1.0),
                (Some("IE00B5BMR087"), "SXR8.DE", 200.0, 1.1),
            ];
            for (j, (isin, symbol, base, follows)) in lines.into_iter().enumerate() {
                let mut close = base;
                let mut candles = Vec::new();
                let mut closes = Vec::new();
                for (k, day) in days.iter().enumerate() {
                    let own = if symbol == WORLD {
                        0.0
                    } else {
                        0.006 * (k as f64 * (1.1 + j as f64)).sin()
                    };
                    close *= 1.0 + follows * market(k) + own;
                    let t = perf::end_of_day(*day) - 6 * 3600;
                    candles.push(crate::market::candles::Candle {
                        t,
                        o: close,
                        h: close,
                        l: close,
                        c: close,
                        v: 1.0,
                    });
                    closes.push((day.to_string(), close));
                }
                repo::candles_store(conn, YAHOO, symbol, "1d", None, &candles, None, 1)?;
                if let Some(isin) = isin {
                    repo::closes_upsert(conn, isin, &closes)?;
                }
            }
            Ok(())
        })
        .await
        .unwrap();
        let view = views(&db, ALL_ACCOUNTS).await;
        let risk = view.risk.as_ref().unwrap();
        assert_eq!(risk.lines.len(), 4);
        assert!(risk.year.volatility.unwrap() > 0.0);
        assert!(risk.year.beta.is_some() && risk.year.drawdown.is_some());
        assert!(risk.lines.iter().all(|line| line.beta.is_some()));
        assert_eq!(risk.correlations.names.len(), 4);
        // Too short a history: nothing is measured.
        let short = with_funds(NaiveDate::from_ymd_opt(2026, 1, 12).unwrap()).await;
        assert!(views(&short, ALL_ACCOUNTS).await.risk.is_none());
    }

    #[tokio::test]
    async fn counts_what_the_accounts_cost() {
        let first = NaiveDate::from_ymd_opt(2026, 1, 12).unwrap();
        let db = with_funds(first).await;
        db.call(move |conn| {
            let ts = perf::end_of_day(first) - 3600;
            // The first purchase of Apple had a fee; a dividend had tax withheld.
            let buy = BrokerOperation {
                fee: 1.0,
                ..operation("US0378331005", "PEA1", ts, Kind::Buy, "BUY").on(Some("US0378331005"))
            };
            let dividend = BrokerOperation {
                quantity: None,
                amount: 10.0,
                tax: 4.0,
                ..operation("dividend", "PEA1", ts, Kind::Dividend, "DIVIDEND")
                    .on(Some("US0378331005"))
            };
            repo::transactions_upsert(conn, &[buy, dividend])?;
            // One fund gives its yearly fees, the other does not.
            let sheet = r#"{"isin":"IE00B4L5Y983","shortName":"Fonds Monde A","typeId":"fund",
                "fundInfo":{"ter":"0.2"}}"#;
            repo::document_save(conn, "IE00B4L5Y983", "instrument", sheet, 1)?;
            repo::closes_upsert(conn, "IE00B4L5Y983", &[("2026-01-12".to_owned(), 300.0)])
        })
        .await
        .unwrap();
        let costs = views(&db, ALL_ACCOUNTS).await.costs;
        assert_eq!((costs.all.orders, costs.all.withheld), (1.0, 4.0));
        // 3 000 held from January 12th to February 12th.
        let fees = 3000.0 * 0.002 * 32.0 / 365.0;
        assert!((costs.all.fund_fees - fees).abs() < 1e-9, "{costs:?}");
        assert_eq!(costs.all.unknown_funds, 1);
        assert!((costs.yearly_fund_fees.unwrap() - 6.0).abs() < 1e-9);
        assert_eq!(costs.year.estimated_tax, Some(0.0));
        // Nothing of the PEA counts for the CTO.
        let cto = views(&db, "CTO").await.costs;
        assert_eq!((cto.all.total, cto.yearly_fund_fees), (0.0, None));
    }

    #[test]
    fn expects_the_dividends_per_share_on_the_quantity_held_now() {
        let at = |year, month, day| {
            perf::end_of_day(NaiveDate::from_ymd_opt(year, month, day).unwrap()) - 3600
        };
        let movement = |ts, kind, shares, amount| Movement {
            ts,
            kind,
            shares,
            amount,
        };
        let entry = |qty, movements| Entry {
            account_kind: "PEA".into(),
            connection_id: "tr".into(),
            isin: ISIN.into(),
            name: "Société".into(),
            qty,
            unpriced: false,
            holding: Holding {
                movements,
                closes: BTreeMap::new(),
            },
        };
        // Two dividends a year; the quantity doubled since.
        let held = entry(
            20.0,
            vec![
                movement(at(2025, 1, 10), Kind::Buy, 10.0, 1000.0),
                // More than a year ago: not counted.
                movement(at(2025, 10, 10), Kind::Dividend, 0.0, 99.0),
                movement(at(2026, 4, 10), Kind::Dividend, 0.0, 5.0),
                movement(at(2026, 10, 9), Kind::Dividend, 0.0, 6.0),
                movement(at(2026, 11, 2), Kind::Buy, 10.0, 1000.0),
            ],
        );
        // Sold since: nothing more is expected.
        let sold = entry(
            0.0,
            vec![
                movement(at(2026, 1, 10), Kind::Buy, 10.0, 1000.0),
                movement(at(2026, 5, 4), Kind::Dividend, 0.0, 8.0),
                movement(at(2026, 6, 4), Kind::Sell, 10.0, 1000.0),
            ],
        );
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let expected = expected_dividends(&[held, sold], today);

        assert!((expected.total - 22.0).abs() < 1e-9, "{}", expected.total);
        let months: Vec<u32> = expected.months.iter().map(|month| month.month).collect();
        assert_eq!(months, [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        let paid: Vec<(u32, f64)> = expected
            .months
            .iter()
            .filter(|month| month.amount > 0.0)
            .map(|month| (month.month, month.amount))
            .collect();
        assert_eq!(paid, [(4, 10.0), (10, 12.0)]);
    }
}

#[cfg(test)]
#[path = "bilan_mesures.rs"]
mod mesures;
