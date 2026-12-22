//! Calls of the Fiche view (§ 7.10): `instrument_sheet`, `technical_sheet`, `news_list`
//! and `open_link`.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use chrono::{Datelike, Days, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::commands::{read_entries, Entry};
use crate::db::repo::{self, HistoryRow, Whose};
use crate::db::Db;
use crate::domain::bilan::paris_day;
use crate::domain::classify::Kind;
use crate::domain::indicators::{self, Line};
use crate::domain::positions::{position, Movement};
use crate::domain::technique::{self, Performance, Season, Timeframe};
use crate::error::AppError;
use crate::events;
use crate::market::candles::{self, Candle, Interval};
use crate::market::Market;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::tr::models::{self, Instrument, StockDetails};
use crate::tr::topics;
use crate::views::actualites;

pub(crate) const STOCK_DETAILS: &str = "stockDetails";
pub(crate) const NEON_NEWS: &str = "neonNews";
pub(crate) const DETAILS_MAX_AGE: i64 = 24 * 3600;
const NEWS_MAX_AGE: i64 = 3600;
const NEWS_SHOWN: usize = 10;
const YEAR_DAYS: u64 = 365;
const NARROW_SPACE: char = '\u{202f}';
const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

// ---- Formatting of the figures that Trade Republic gives ----

/// A number the way French readers write it: `1 234,56`.
fn fr(value: f64, decimals: usize) -> String {
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(NARROW_SPACE);
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push(',');
        grouped.push_str(fraction);
    }
    // A value that rounds to zero has no sign.
    let negative = value < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0');
    if negative {
        format!("−{grouped}")
    } else {
        grouped
    }
}

fn currency_symbol(code: Option<&str>) -> String {
    match code {
        None | Some("EUR") => "€".to_owned(),
        Some("USD") => "$".to_owned(),
        Some(other) => format!(" {other}"),
    }
}

/// `179,4 Md€`, `12,5 M€` or `950 €`.
fn big_money(value: f64, currency: Option<&str>) -> String {
    let symbol = currency_symbol(currency);
    if value.abs() >= 1e9 {
        format!("{} Md{symbol}", fr(value / 1e9, 1))
    } else if value.abs() >= 1e6 {
        format!("{} M{symbol}", fr(value / 1e6, 1))
    } else {
        format!(
            "{}{}{symbol}",
            fr(value, 0),
            if symbol.starts_with(' ') { "" } else { " " }
        )
    }
}

fn money(value: f64, currency: Option<&str>) -> String {
    let symbol = currency_symbol(currency);
    format!(
        "{}{}{symbol}",
        fr(value, 2),
        if symbol.starts_with(' ') { "" } else { " " }
    )
}

/// `30 nov. 2026`.
fn date_fr(day: NaiveDate) -> String {
    format!(
        "{} {} {}",
        day.day(),
        MONTHS[day.month0() as usize],
        day.year()
    )
}

fn day_of_millis(millis: f64) -> Option<NaiveDate> {
    paris_day((millis / 1000.0) as i64)
}

// ---- What the instrument sheet shows ----

#[derive(Serialize)]
pub(crate) struct SheetTag {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) name: String,
}

#[derive(Serialize)]
pub(crate) struct Figure {
    pub(crate) label: String,
    pub(crate) value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Analysts {
    pub(crate) buy: u32,
    pub(crate) hold: u32,
    pub(crate) sell: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target_avg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target_high: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target_low: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct EventLine {
    pub(crate) day: NaiveDate,
    pub(crate) label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SheetPosition {
    pub(crate) account: &'static str,
    pub(crate) qty: f64,
    pub(crate) pru: f64,
    pub(crate) value: f64,
    /// No price is known: `value` is what was last paid.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unpriced: bool,
    pub(crate) latent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) latent_pct: Option<f64>,
    pub(crate) weight_pct: f64,
    pub(crate) realized: f64,
    pub(crate) dividends: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) first_buy: Option<NaiveDate>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryLine {
    pub(crate) ts: i64,
    pub(crate) kind: &'static str,
    pub(crate) account: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) qty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) price: Option<f64>,
    pub(crate) amount: f64,
    pub(crate) fee: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pru_after: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetView {
    pub(crate) tags: Vec<SheetTag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    pub(crate) key_figures: Vec<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) analysts: Option<Analysts>,
    pub(crate) events: Vec<EventLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fund: Option<Vec<Figure>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) high52: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) low52: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) updated_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) position: Option<SheetPosition>,
    pub(crate) history: Vec<HistoryLine>,
}

pub(crate) fn figure(label: &str, value: String) -> Figure {
    Figure {
        label: label.to_owned(),
        value,
    }
}

/// One line per figure that Trade Republic gives for a company, in the order of the plan.
pub(crate) fn key_figures(details: &StockDetails, instrument: Option<&Instrument>) -> Vec<Figure> {
    let company = &details.company;
    let mut lines = Vec::new();
    if let Some(cap) = company.market_cap_snapshot {
        lines.push(figure(
            "Capitalisation",
            big_money(cap, company.market_cap_currency.as_deref()),
        ));
    }
    if let Some(ratio) = company.pe_ratio_snapshot {
        lines.push(figure("PER", fr(ratio, 2)));
    }
    // The yield of the last complete year; the snapshot field is always empty.
    let yield_value = details
        .aggregated_dividends
        .iter()
        .filter(|year| year.projected == Some(false))
        .max_by(|a, b| a.period_start_date.cmp(&b.period_start_date))
        .and_then(|year| year.yield_value);
    if let Some(fraction) = yield_value {
        lines.push(figure(
            "Rendement du dividende",
            format!("{} %", fr(fraction * 100.0, 2)),
        ));
    }
    if let Some(eps) = company.eps {
        lines.push(figure(
            "Bénéfice par action",
            money(eps, company.eps_currency.as_deref()),
        ));
    }
    if let Some(beta) = company.beta {
        lines.push(figure("Bêta", fr(beta, 2)));
    }
    if let Some(staff) = company.employee_count {
        lines.push(figure("Effectif", fr(staff, 0)));
    }
    let ipo = instrument
        .and_then(|sheet| sheet.company.as_ref())
        .and_then(|company| company.ipo_date)
        .and_then(day_of_millis);
    if let Some(day) = ipo {
        lines.push(figure("Introduction en bourse", date_fr(day)));
    }
    lines
}

/// The figures of a fund, from its instrument sheet.
pub(crate) fn fund_figures(instrument: &Instrument) -> Vec<Figure> {
    let mut lines = Vec::new();
    let Some(info) = &instrument.fund_info else {
        return lines;
    };
    if let Some(ter) = info.ter {
        lines.push(figure("Frais annuels", format!("{} %", fr(ter, 2))));
    }
    if let Some(cap) = instrument.market_cap.as_ref().and_then(|cap| cap.value) {
        let currency = instrument
            .market_cap
            .as_ref()
            .and_then(|cap| cap.currency_id.as_deref());
        lines.push(figure("Encours du fonds", big_money(cap, currency)));
    }
    if let Some(method) = &info.method {
        let text = match method.as_str() {
            "physical" => "Physique",
            "synthetic" => "Synthétique",
            other => other,
        };
        lines.push(figure("Réplication", text.to_owned()));
    }
    if let Some(profits) = &info.use_of_profits {
        let text = match profits.as_str() {
            "accumulating" => "Capitalisés".to_owned(),
            "distributing" => "Distribués".to_owned(),
            other => info
                .use_of_profits_display_name
                .clone()
                .unwrap_or_else(|| other.to_owned()),
        };
        lines.push(figure("Dividendes", text));
    }
    let launch = info
        .launch_date
        .as_deref()
        .and_then(|text| text.parse::<NaiveDate>().ok());
    if let Some(day) = launch {
        lines.push(figure("Date de création", date_fr(day)));
    }
    lines
}

/// Buy and sell opinions grouped in three: `buy` with `outperform`, `sell` with
/// `underperform`.
pub(crate) fn analysts(details: &StockDetails) -> Option<Analysts> {
    let count = |value: Option<f64>| value.unwrap_or(0.0).max(0.0).round() as u32;
    let opinions = details.analyst_rating.recommendations.as_ref()?;
    let buy = count(opinions.buy) + count(opinions.outperform);
    let hold = count(opinions.hold);
    let sell = count(opinions.sell) + count(opinions.underperform);
    if buy + hold + sell == 0 {
        return None;
    }
    let target = details.analyst_rating.target_price.as_ref();
    Some(Analysts {
        buy,
        hold,
        sell,
        target_avg: target.and_then(|target| target.average),
        target_high: target.and_then(|target| target.high),
        target_low: target.and_then(|target| target.low),
    })
}

/// The events to come, from `today`, oldest first.
pub(crate) fn agenda(details: &StockDetails, today: NaiveDate) -> Vec<EventLine> {
    let mut lines: Vec<EventLine> = details
        .events
        .iter()
        .filter_map(|event| {
            let day = event.timestamp.and_then(day_of_millis)?;
            if day < today {
                return None;
            }
            let amount = event
                .dividend
                .as_ref()
                .and_then(|dividend| Some((dividend.amount?, dividend.amount_currency.as_deref())));
            let label = match (event.kind.as_deref(), amount) {
                (Some("DIVIDEND"), Some((amount, currency))) => {
                    format!("Détachement du dividende : {}", money(amount, currency))
                }
                _ => event.title.clone(),
            };
            Some(EventLine { day, label })
        })
        .collect();
    lines.sort_by_key(|line| line.day);
    lines
}

pub(crate) fn account_label(kind: &str) -> &'static str {
    match kind {
        "PEA" => "PEA",
        "CTO" => "CTO",
        _ => "CRYPTO",
    }
}

/// The operations, most recent first, with the cost of the shares held after each one.
pub(crate) fn history_lines(rows: &[HistoryRow]) -> Vec<HistoryLine> {
    let mut by_account: BTreeMap<&str, Vec<Movement>> = BTreeMap::new();
    let mut lines: Vec<HistoryLine> = rows
        .iter()
        .map(|row| {
            let movements = by_account.entry(&row.account_kind).or_default();
            movements.push(row.movement);
            let after = position(movements.iter());
            let movement = &row.movement;
            let traded = movement.kind != Kind::Dividend;
            HistoryLine {
                ts: movement.ts,
                kind: match movement.kind {
                    Kind::Buy => "BUY",
                    Kind::Sell => "SELL",
                    _ => "DIVIDEND",
                },
                account: account_label(&row.account_kind),
                qty: traded.then_some(movement.shares),
                price: traded
                    .then(|| {
                        row.price.or_else(|| {
                            (movement.shares > 0.0).then(|| movement.amount / movement.shares)
                        })
                    })
                    .flatten(),
                amount: movement.amount,
                fee: row.fee,
                pru_after: (traded && after.qty > 0.0).then_some(after.pru),
            }
        })
        .collect();
    lines.reverse();
    lines
}

pub(crate) fn sheet_position(
    entries: &[Entry],
    isin: &str,
    prices: &PriceBoard,
) -> Option<SheetPosition> {
    let mine: Vec<&Entry> = entries.iter().filter(|entry| entry.isin == isin).collect();
    let qty: f64 = mine.iter().map(|entry| entry.qty).sum();
    if qty <= 0.0 {
        return None;
    }
    let value: f64 = mine.iter().map(|entry| entry.value(prices)).sum();
    let cost: f64 = mine.iter().map(|entry| entry.cost()).sum();
    let total: f64 = entries.iter().map(|entry| entry.value(prices)).sum();
    let account = ["PEA", "CTO", "CRYPTO"]
        .into_iter()
        .find(|kind| {
            mine.iter()
                .any(|entry| entry.qty > 0.0 && entry.account_kind == *kind)
        })
        .unwrap_or("CTO");
    let positions: Vec<_> = mine
        .iter()
        .map(|entry| position(entry.holding.movements.iter()))
        .collect();
    let first_buy = mine
        .iter()
        .flat_map(|entry| &entry.holding.movements)
        .filter(|movement| movement.kind == Kind::Buy)
        .map(|movement| movement.ts)
        .min()
        .and_then(paris_day);
    Some(SheetPosition {
        account: account_label(account),
        qty,
        pru: cost / qty,
        value,
        unpriced: mine.iter().any(|entry| entry.unpriced),
        latent: value - cost,
        latent_pct: (cost > 0.0).then(|| (value / cost - 1.0) * 100.0),
        weight_pct: if total > 0.0 {
            value / total * 100.0
        } else {
            0.0
        },
        realized: positions.iter().map(|p| p.realized).sum(),
        dividends: positions.iter().map(|p| p.dividends).sum(),
        first_buy,
    })
}

/// Everything read from the database for one sheet.
pub(crate) struct Stored {
    kind: String,
    tags: Vec<(String, String)>,
    details: Option<(String, i64)>,
    news_at: Option<i64>,
    instrument: Option<String>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) history: Vec<HistoryRow>,
}

pub(crate) fn read_stored(
    conn: &mut rusqlite::Connection,
    whose: &Whose,
    isin: &str,
) -> Result<Stored, AppError> {
    Ok(Stored {
        kind: repo::instrument_get(conn, isin)?.map_or_else(|| "OTHER".to_owned(), |row| row.kind),
        tags: repo::tags(conn, isin)?,
        details: repo::document_get(conn, isin, STOCK_DETAILS)?,
        news_at: repo::document_get(conn, isin, NEON_NEWS)?.map(|(_, at)| at),
        instrument: repo::document_get(conn, isin, "instrument")?.map(|(json, _)| json),
        entries: read_entries(conn, whose)?,
        history: repo::history(conn, whose, isin)?,
    })
}

/// The chart series of an instrument.
pub(crate) struct Series {
    pub(crate) source: String,
    pub(crate) symbol: String,
    pub(crate) label: String,
    pub(crate) currency: Option<String>,
}

/// The chosen exchange, else the main one.
pub(crate) async fn chart_series(db: &Db, isin: &str) -> Result<Option<Series>, AppError> {
    let isin = isin.to_owned();
    db.call(move |conn| series_of(conn, &isin)).await
}

/// As `chart_series`, from within a call to the database.
pub(crate) fn series_of(
    conn: &rusqlite::Connection,
    isin: &str,
) -> Result<Option<Series>, AppError> {
    let sources = repo::sources(conn, isin)?;
    let (source, symbol) = match repo::chart_choice(conn, isin)? {
        Some(choice) => choice,
        None => match sources.first() {
            Some(main) => (main.source.clone(), main.symbol.clone()),
            None => return Ok(None),
        },
    };
    let label = sources
        .iter()
        .find(|row| row.source == source && row.symbol == symbol)
        .map_or_else(|| symbol.clone(), |row| row.label.clone());
    let currency = repo::source_currency(conn, &source, &symbol)?;
    Ok(Some(Series {
        source,
        symbol,
        label,
        currency,
    }))
}

/// One candle per Paris day: the last one of the day.
pub(crate) fn by_day(candles: Vec<Candle>) -> Vec<Candle> {
    let mut kept: Vec<Candle> = Vec::with_capacity(candles.len());
    let mut last_day = None;
    for candle in candles {
        let day = paris_day(candle.t);
        if day.is_some() && day == last_day {
            if let Some(slot) = kept.last_mut() {
                *slot = candle;
            }
        } else {
            kept.push(candle);
            last_day = day;
        }
    }
    kept
}

pub(crate) fn daily_closes(candles: &[Candle]) -> BTreeMap<NaiveDate, f64> {
    candles
        .iter()
        .filter_map(|candle| Some((paris_day(candle.t)?, candle.c)))
        .collect()
}

/// Highest and lowest close of the year before the last candle.
pub(crate) fn high_low_52(candles: &[Candle]) -> Option<(f64, f64)> {
    let closes = daily_closes(candles);
    let (&last, _) = closes.iter().next_back()?;
    let from = last.checked_sub_days(Days::new(YEAR_DAYS))?;
    let year = closes.range(from..).map(|(_, close)| *close);
    let high = year.clone().fold(f64::NEG_INFINITY, f64::max);
    let low = year.fold(f64::INFINITY, f64::min);
    Some((high, low))
}

/// The sheet of an instrument, read from the cache; shared by the screen and by Claude.
/// Also gives when the detailed sheet and the news were read.
pub(crate) async fn build_sheet(
    db: &Db,
    whose: &Whose,
    market: &Market,
    prices: &PriceBoard,
    isin: &str,
) -> Result<(SheetView, Option<i64>, Option<i64>), AppError> {
    let key = isin.to_owned();
    let owner = whose.clone();
    let stored = db.call(move |conn| read_stored(conn, &owner, &key)).await?;
    let ages = (stored.details.as_ref().map(|(_, at)| *at), stored.news_at);

    let details: StockDetails = stored
        .details
        .as_ref()
        .and_then(|(json, _)| serde_json::from_str(json).ok())
        .unwrap_or_default();
    let instrument: Option<Instrument> = stored
        .instrument
        .as_deref()
        .and_then(|json| serde_json::from_str(json).ok());
    let description = details
        .company
        .description
        .clone()
        .filter(|text| !text.trim().is_empty());
    let fund = (stored.kind == "ETF")
        .then(|| instrument.as_ref().map(fund_figures))
        .flatten()
        .filter(|lines| !lines.is_empty());
    let (high52, low52) = match chart_series(db, isin).await? {
        Some(series) => {
            let daily = market
                .cached(&series.source, &series.symbol, Interval::D1)
                .await?;
            high_low_52(&daily).unzip()
        }
        None => (None, None),
    };
    let view = SheetView {
        tags: stored
            .tags
            .into_iter()
            .map(|(kind, name)| SheetTag { kind, name })
            .collect(),
        description,
        key_figures: if stored.kind == "STOCK" {
            key_figures(&details, instrument.as_ref())
        } else {
            Vec::new()
        },
        analysts: analysts(&details),
        events: agenda(&details, today()),
        fund,
        high52,
        low52,
        updated_at: stored.details.map(|(_, at)| at),
        position: sheet_position(&stored.entries, isin, prices),
        history: history_lines(&stored.history),
    };
    Ok((view, ages.0, ages.1))
}

#[tauri::command]
pub async fn instrument_sheet(
    app: AppHandle,
    state: State<'_, AppState>,
    connection: String,
    isin: String,
) -> Result<SheetView, AppError> {
    let whose = Whose::Of(connection);
    let (view, details_at, news_at) =
        build_sheet(&state.db, &whose, &state.market, &state.prices, &isin).await?;
    refresh_in_background(&app, &state, &isin, details_at, news_at);
    Ok(view)
}

/// Asks again for the detailed sheet and the news when they are old, and tells the screen.
fn refresh_in_background(
    app: &AppHandle,
    state: &AppState,
    isin: &str,
    details_at: Option<i64>,
    news_at: Option<i64>,
) {
    let now = Utc::now().timestamp();
    let old_details = details_at.is_none_or(|at| now - at > DETAILS_MAX_AGE);
    let old_news = news_at.is_none_or(|at| now - at > NEWS_MAX_AGE);
    if !(old_details || old_news) {
        return;
    }
    let Ok(channel) = state.channel() else {
        return;
    };
    let inserted = state
        .sheet_refreshing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(isin.to_owned());
    if !inserted {
        return;
    }
    let (app, isin) = (app.clone(), isin.to_owned());
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut changed = false;
        for (topic, wanted) in [(STOCK_DETAILS, old_details), (NEON_NEWS, old_news)] {
            if !wanted {
                continue;
            }
            let answer = if topic == STOCK_DETAILS {
                topics::stock_details(&channel, &isin).await
            } else {
                topics::neon_news(&channel, &isin).await
            };
            // A refusal is recorded by the channel.
            if let Ok(answer) = answer {
                changed |= save_answer(&state, &isin, topic, answer).await;
            }
        }
        state
            .sheet_refreshing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&isin);
        if changed {
            events::sheet_updated(&app, isin);
        }
    });
}

/// Keeps an answer that has the expected shape; reports the others.
pub(crate) async fn save_answer(
    state: &AppState,
    isin: &str,
    topic: &'static str,
    answer: serde_json::Value,
) -> bool {
    let valid = if topic == STOCK_DETAILS {
        models::read::<StockDetails>(answer.clone()).map(|_| ())
    } else {
        models::read_news(answer.clone()).map(|_| ())
    };
    if let Err(error) = valid {
        state
            .errors
            .record_error("TRADE_REPUBLIC", topic, &format!("{isin} : {error}"))
            .await;
        return false;
    }
    let (key, json, now) = (isin.to_owned(), answer.to_string(), Utc::now().timestamp());
    state
        .db
        .call(move |conn| repo::document_save(conn, &key, topic, &json, now))
        .await
        .is_ok()
}

// ---- What the technical analysis shows ----

#[derive(Serialize)]
pub struct Bar {
    pub(crate) t: i64,
    pub(crate) o: f64,
    pub(crate) h: f64,
    pub(crate) l: f64,
    pub(crate) c: f64,
}

#[derive(Serialize)]
pub struct MacdLines {
    pub(crate) macd: Line,
    pub(crate) signal: Line,
    pub(crate) histogram: Line,
}

#[derive(Serialize)]
pub struct StochLines {
    pub(crate) k: Line,
    pub(crate) d: Line,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TechnicalView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) last_day: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) mm200_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) atr: Option<f64>,
    pub(crate) daily: Vec<Bar>,
    pub(crate) sma50: Line,
    pub(crate) sma200: Line,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) macd: Option<MacdLines>,
    pub(crate) rsi: Line,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) stoch: Option<StochLines>,
    pub(crate) performances: Vec<Performance>,
    pub(crate) timeframes: Vec<Timeframe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) season: Option<Season>,
}

/// Everything the technical sections show, from the daily and hourly candles.
pub(crate) fn technical_view(
    series: &Series,
    daily: Vec<Candle>,
    hourly: &[Candle],
    today: NaiveDate,
) -> TechnicalView {
    let daily = by_day(daily);
    let closes: Vec<f64> = daily.iter().map(|candle| candle.c).collect();
    let highs: Vec<f64> = daily.iter().map(|candle| candle.h).collect();
    let lows: Vec<f64> = daily.iter().map(|candle| candle.l).collect();
    let sma50 = indicators::sma(&closes, 50);
    let sma200 = indicators::sma(&closes, 200);
    let last_close = closes.last().copied();
    let mm200_pct = last_close
        .zip(sma200.last().copied().flatten())
        .map(|(close, average)| (close / average - 1.0) * 100.0);
    let atr = indicators::atr(&highs, &lows, &closes, 14)
        .last()
        .copied()
        .flatten();
    let macd = indicators::macd(&closes, 12, 26, 9);
    let stoch = indicators::stochastic(&highs, &lows, &closes, 14, 3, 3);
    let by_closes = daily_closes(&daily);
    let (start, end) = technique::season_window(today);
    let weekly = candles::weekly(&daily);
    let four = technique::four_hours(hourly);
    TechnicalView {
        source_label: Some(series.label.clone()),
        currency: series.currency.clone(),
        last_day: daily.last().and_then(|candle| paris_day(candle.t)),
        mm200_pct,
        atr,
        sma50,
        sma200,
        rsi: indicators::rsi(&closes, 14),
        macd: Some(MacdLines {
            macd: macd.macd,
            signal: macd.signal,
            histogram: macd.histogram,
        }),
        stoch: Some(StochLines {
            k: stoch.k,
            d: stoch.d,
        }),
        performances: technique::performances(&by_closes),
        timeframes: vec![
            technique::timeframe("Hebdo", &weekly),
            technique::timeframe("Jour", &daily),
            technique::timeframe("4 heures", &four),
            technique::timeframe("1 heure", hourly),
        ],
        season: technique::seasonality(&by_closes, start, end, today),
        daily: daily
            .iter()
            .map(|candle| Bar {
                t: candle.t,
                o: candle.o,
                h: candle.h,
                l: candle.l,
                c: candle.c,
            })
            .collect(),
    }
}

/// The technical sections of an instrument computed from the candles in the cache only.
pub(crate) struct TechnicalData {
    pub(crate) series: Series,
    /// One candle per Paris day.
    pub(crate) daily: Vec<Candle>,
    pub(crate) hourly: Vec<Candle>,
    pub(crate) view: TechnicalView,
}

/// `None` when the instrument has no chart series or no daily candle in the cache.
pub(crate) async fn technical_data(
    db: &Db,
    market: &Market,
    isin: &str,
    today: NaiveDate,
) -> Result<Option<TechnicalData>, AppError> {
    let Some(series) = chart_series(db, isin).await? else {
        return Ok(None);
    };
    let daily = market
        .cached(&series.source, &series.symbol, Interval::D1)
        .await?;
    if daily.is_empty() {
        return Ok(None);
    }
    let hourly = market
        .cached(&series.source, &series.symbol, Interval::H1)
        .await?;
    let daily = by_day(daily);
    let view = technical_view(&series, daily.clone(), &hourly, today);
    Ok(Some(TechnicalData {
        series,
        daily,
        hourly,
        view,
    }))
}

/// Candles of the chosen exchange, else of the main one. Answers from the cache, completes
/// it behind and tells the screen with `sheet-updated` when candles were added.
#[tauri::command]
pub async fn technical_sheet(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<TechnicalView, AppError> {
    let Some(series) = chart_series(&state.db, &isin).await? else {
        return Ok(TechnicalView::default());
    };
    let market = &state.market;
    let mut daily = market
        .cached(&series.source, &series.symbol, Interval::D1)
        .await?;
    if daily.is_empty() {
        // A failure is recorded by the request; the sheet then stays without a chart.
        let _ = market
            .refresh(&series.source, &series.symbol, Interval::D1, false)
            .await;
        daily = market
            .cached(&series.source, &series.symbol, Interval::D1)
            .await?;
    }
    let hourly = market
        .cached(&series.source, &series.symbol, Interval::H1)
        .await?;

    let for_market = Arc::clone(market);
    let (source, symbol) = (series.source.clone(), series.symbol.clone());
    let was_empty = daily.is_empty();
    tauri::async_runtime::spawn(async move {
        let mut added = false;
        for interval in [Interval::D1, Interval::H1] {
            // Recorded by the request when it fails.
            if let Ok(true) = for_market.refresh(&source, &symbol, interval, false).await {
                added = true;
            }
        }
        if added && !was_empty {
            events::sheet_updated(&app, isin);
        }
    });
    // Without any candle there is nothing to compute.
    if daily.is_empty() {
        return Ok(TechnicalView {
            source_label: Some(series.label),
            currency: series.currency,
            ..TechnicalView::default()
        });
    }
    Ok(technical_view(&series, daily, &hourly, today()))
}

#[derive(Serialize)]
pub struct NewsView {
    pub(crate) ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<String>,
    pub(crate) title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) url: Option<String>,
}

pub(crate) fn is_https(url: &str) -> bool {
    url.starts_with("https://")
}

/// The latest news kept for an instrument, most recent first.
pub(crate) async fn news_items(db: &Db, isin: &str) -> Result<Vec<NewsView>, AppError> {
    let key = isin.to_owned();
    let stored = db
        .call(move |conn| repo::document_get(conn, &key, NEON_NEWS))
        .await?;
    let Some((json, _)) = stored else {
        return Ok(Vec::new());
    };
    let Ok(value) = serde_json::from_str(&json) else {
        return Ok(Vec::new());
    };
    let mut items = models::read_news(value).unwrap_or_default();
    items.sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
    Ok(items
        .into_iter()
        .take(NEWS_SHOWN)
        .map(|item| NewsView {
            ts: (item.created_at / 1000.0) as i64,
            source: item.source.filter(|source| !source.trim().is_empty()),
            title: item.headline,
            url: item.url.filter(|url| is_https(url)),
        })
        .collect())
}

#[tauri::command]
pub async fn news_list(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<Vec<NewsView>, AppError> {
    // The headlines of the press when they are turned on, else those of Trade Republic.
    match actualites::instrument_headlines(&app, &state, &isin).await? {
        Some(headlines) if !headlines.is_empty() => Ok(headlines
            .into_iter()
            .map(|headline| NewsView {
                ts: headline.ts,
                source: headline.source,
                title: headline.title,
                url: Some(headline.url),
            })
            .collect()),
        _ => news_items(&state.db, &isin).await,
    }
}

/// Opens an address in the browser. Only `https://` addresses are accepted.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> Result<(), AppError> {
    if !is_https(&url) {
        return Err(AppError::Invalid(
            "Seules les adresses https:// peuvent être ouvertes.".into(),
        ));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| AppError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::model::BrokerOperation;
    use crate::db::Db;

    fn details(name: &str) -> StockDetails {
        let text = match name {
            "fr" => include_str!("../../../docs/tr-samples/stockDetails-fr.json"),
            "us" => include_str!("../../../docs/tr-samples/stockDetails-us.json"),
            _ => include_str!("../../../docs/tr-samples/stockDetails-etf.json"),
        };
        serde_json::from_str(text).unwrap()
    }

    fn instrument(name: &str) -> Instrument {
        let text = match name {
            "fr" => include_str!("../../../docs/tr-samples/instrument-fr.json"),
            _ => include_str!("../../../docs/tr-samples/instrument-etf.json"),
        };
        serde_json::from_str(text).unwrap()
    }

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    #[test]
    fn writes_numbers_the_french_way() {
        assert_eq!(fr(1234.5, 2), "1\u{202f}234,50");
        assert_eq!(fr(-0.004, 2), "0,00");
        assert_eq!(fr(-12.3, 1), "−12,3");
        assert_eq!(fr(102_887.0, 0), "102\u{202f}887");
        assert_eq!(big_money(179_396_700_000.0, Some("EUR")), "179,4 Md€");
        assert_eq!(big_money(808_928_966.87, Some("EUR")), "808,9 M€");
        assert_eq!(big_money(950.0, None), "950 €");
        assert_eq!(money(5.2896, Some("EUR")), "5,29 €");
        assert_eq!(date_fr(day(2026, 11, 30)), "30 nov. 2026");
    }

    #[test]
    fn lists_the_key_figures_found_for_a_company() {
        let lines = key_figures(&details("fr"), Some(&instrument("fr")));
        let shown: Vec<(&str, &str)> = lines
            .iter()
            .map(|line| (line.label.as_str(), line.value.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Capitalisation", "179,4 Md€"),
                ("PER", "8,60"),
                ("Rendement du dividende", "5,83 %"),
                ("Bénéfice par action", "5,29 €"),
                ("Bêta", "0,26"),
                ("Effectif", "102\u{202f}887"),
                ("Introduction en bourse", "26 sept. 1973"),
            ]
        );
        // The American stock has no yield and no description.
        let us = key_figures(&details("us"), None);
        assert!(us.iter().all(|line| line.label != "Rendement du dividende"));
        assert!(key_figures(&details("etf"), None).is_empty());
    }

    #[test]
    fn lists_the_figures_of_a_fund() {
        let lines = fund_figures(&instrument("etf"));
        let shown: Vec<(&str, &str)> = lines
            .iter()
            .map(|line| (line.label.as_str(), line.value.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Frais annuels", "0,19 %"),
                ("Encours du fonds", "808,9 M€"),
                ("Réplication", "Physique"),
                ("Dividendes", "Capitalisés"),
                ("Date de création", "13 avr. 2011"),
            ]
        );
    }

    #[test]
    fn groups_the_five_opinions_in_three() {
        let result = analysts(&details("fr")).unwrap();
        assert_eq!((result.buy, result.hold, result.sell), (17, 6, 0));
        assert!((result.target_avg.unwrap() - 88.786_5).abs() < 1e-3);
        assert!(result.target_high.unwrap() > result.target_low.unwrap());
        assert!(analysts(&details("etf")).is_none());
    }

    #[test]
    fn the_agenda_keeps_the_events_to_come() {
        let lines = agenda(&details("fr"), day(2026, 11, 30));
        assert_eq!(lines.len(), 9);
        assert_eq!(lines[0].day, day(2026, 12, 31));
        assert_eq!(lines[0].label, "Détachement du dividende : 0,90 €");
        assert_eq!(lines[1].label, "Communiqué financier");
        assert!(lines.windows(2).all(|pair| pair[0].day <= pair[1].day));
        let later = agenda(&details("fr"), day(2027, 1, 1));
        assert_eq!(later.len(), 8);
        assert!(agenda(&details("etf"), day(2026, 11, 30)).is_empty());
    }

    fn row(account: &str, ts: i64, kind: Kind, shares: f64, amount: f64) -> HistoryRow {
        HistoryRow {
            account_kind: account.to_owned(),
            movement: Movement {
                ts,
                kind,
                shares,
                amount,
            },
            price: None,
            fee: 1.0,
        }
    }

    #[test]
    fn the_history_gives_the_cost_after_each_operation_by_account() {
        let rows = [
            row("PEA", 1, Kind::Buy, 10.0, 1001.0),
            row("CTO", 2, Kind::Buy, 1.0, 50.0),
            row("PEA", 3, Kind::Buy, 10.0, 1201.0),
            row("PEA", 4, Kind::Dividend, 0.0, 12.0),
            row("PEA", 5, Kind::Sell, 20.0, 2500.0),
        ];
        let lines = history_lines(&rows);
        assert_eq!(lines.len(), 5);
        // Most recent first.
        assert_eq!(lines[0].kind, "SELL");
        assert_eq!(lines[0].pru_after, None);
        assert_eq!(lines[1].kind, "DIVIDEND");
        assert_eq!(
            (lines[1].qty, lines[1].price, lines[1].pru_after),
            (None, None, None)
        );
        assert!((lines[2].pru_after.unwrap() - 110.10).abs() < 1e-9);
        assert_eq!(lines[3].account, "CTO");
        assert!((lines[3].pru_after.unwrap() - 50.0).abs() < 1e-9);
        assert!((lines[4].pru_after.unwrap() - 100.10).abs() < 1e-9);
        // The price falls back on amount / shares.
        assert!((lines[4].price.unwrap() - 100.10).abs() < 1e-9);
        assert_eq!(lines[4].fee, 1.0);
    }

    fn operation(id: &str, account: &str, ts: i64, kind: Kind, tr_type: &str) -> BrokerOperation {
        BrokerOperation {
            quantity: Some(10.0),
            price: Some(100.1),
            amount: 1001.0,
            fee: 1.0,
            ..BrokerOperation::sample(id, account, ts, kind, tr_type).on(Some("FR0000120271"))
        }
    }

    #[tokio::test]
    async fn reads_the_stored_documents_tags_and_history_of_an_instrument() {
        let db = Db::open_in_memory().unwrap();
        let (document, tags, rows) = db
            .call(|conn| {
                repo::account_upsert(conn, "A1", "PEA", "PEA")?;
                repo::account_upsert(conn, "A2", "CTO", "CTO")?;
                repo::transactions_upsert(
                    conn,
                    &[
                        operation("t2", "A2", 200, Kind::Buy, "BUY"),
                        operation("t1", "A1", 100, Kind::Buy, "BUY"),
                        operation("t3", "A1", 300, Kind::Ignore, "TRANSFER_IN"),
                    ],
                )?;
                repo::tags_replace(
                    conn,
                    "FR0000120271",
                    &[
                        ("sector".into(), "oil".into(), "Pétrole & Gaz".into()),
                        ("country".into(), "FR".into(), "France".into()),
                    ],
                )?;
                repo::document_save(conn, "FR0000120271", STOCK_DETAILS, "{}", 5)?;
                Ok((
                    repo::document_get(conn, "FR0000120271", STOCK_DETAILS)?,
                    repo::tags(conn, "FR0000120271")?,
                    repo::history(conn, &repo::Whose::Every, "FR0000120271")?,
                ))
            })
            .await
            .unwrap();
        assert_eq!(document, Some(("{}".to_owned(), 5)));
        assert_eq!(tags[0], ("country".to_owned(), "France".to_owned()));
        assert_eq!(tags.len(), 2);
        // The transfer is not an operation of the history; the oldest comes first.
        let accounts: Vec<&str> = rows.iter().map(|row| row.account_kind.as_str()).collect();
        assert_eq!(accounts, ["PEA", "CTO"]);
        assert_eq!(rows[0].price, Some(100.1));
        assert_eq!(rows[0].fee, 1.0);
    }

    #[test]
    fn only_https_links_are_followed() {
        assert!(is_https("https://example.com/a"));
        assert!(!is_https("http://example.com/a"));
        assert!(!is_https("file:///C:/Windows/notepad.exe"));
        assert!(!is_https("javascript:alert(1)"));
    }

    fn candle(day: NaiveDate, close: f64) -> Candle {
        let ts = chrono::TimeZone::from_utc_datetime(&Utc, &day.and_hms_opt(10, 0, 0).unwrap())
            .timestamp();
        Candle {
            t: ts,
            o: close - 0.5,
            h: close + 1.0,
            l: close - 1.0,
            c: close,
            v: 1.0,
        }
    }

    #[test]
    fn the_technical_view_is_computed_from_the_daily_candles() {
        let mut candles = Vec::new();
        let mut current = day(2024, 1, 1);
        let mut price = 100.0;
        while current <= day(2026, 11, 30) {
            price *= 1.001;
            candles.push(candle(current, price));
            current = current.succ_opt().unwrap();
        }
        let series = Series {
            source: "YAHOO".into(),
            symbol: "X".into(),
            label: "Euronext Paris".into(),
            currency: Some("EUR".into()),
        };
        let view = technical_view(&series, candles.clone(), &[], day(2026, 11, 30));
        assert_eq!(view.last_day, Some(day(2026, 11, 30)));
        assert_eq!(view.daily.len(), candles.len());
        assert_eq!(view.sma200.len(), view.daily.len());
        assert!(view.mm200_pct.unwrap() > 0.0);
        assert!(view.atr.unwrap() > 0.0);
        assert_eq!(view.performances.len(), 8);
        assert_eq!(view.timeframes.len(), 4);
        assert_eq!(view.timeframes[1].unit, "Jour");
        assert_eq!(view.timeframes[3].reading, "Neutre");
        // Three years of data are not enough to see five full years of a window.
        assert!(view.season.is_none());
        let (high, low) = high_low_52(&candles).unwrap();
        assert!(high > low);
        assert!((high - candles.last().unwrap().c).abs() < 1e-9);
    }
}
