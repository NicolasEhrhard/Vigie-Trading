//! Calls of the Fiscalité view (§ 7.10): `tax_year`, `tax_simulate`, `tax_export` and
//! `open_folder`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::broker::catalogue::TRADE_REPUBLIC_CONNECTION;
use crate::commands::{read_entries, Entry};
use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::bilan::paris_day;
use crate::domain::declaration::{self, Declaration};
use crate::domain::tax::{
    self, Account, Closes, Comparison, Countdown, CryptoSimulation, CtoSimulation, HeldLine,
    Inputs, Op, PeaInput, PeaSimulation, Rates, TaxYear,
};
use crate::error::AppError;
use crate::state::AppState;
use crate::sync::PriceBoard;

/// Folder of `Documents` that holds the files written by the application.
const EXPORT_DIR: &str = "Mon suivi";
/// The notification of the five years of the PEA has been shown.
const FIVE_YEARS_KEY: &str = "tax.pea_five_years_notified";
/// Marginal rates of income tax, in percent.
const BRACKETS: [f64; 5] = [0.0, 11.0, 30.0, 41.0, 45.0];
const BOM: &str = "\u{feff}";
const LINE_END: &str = "\r\n";
const YEARS: std::ops::RangeInclusive<i32> = 1970..=2200;

fn today() -> NaiveDate {
    Utc::now().with_timezone(&Paris).date_naive()
}

fn check_year(year: i32) -> Result<(), AppError> {
    if YEARS.contains(&year) {
        Ok(())
    } else {
        Err(AppError::Invalid(format!("Année invalide : {year}")))
    }
}

/// A number typed by the user, with a comma or a point.
fn parse_number(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// What the user can change on the screen.
struct Settings {
    rates: Rates,
    prior_deposits: f64,
    open_date: Option<NaiveDate>,
    /// Marginal rate of income tax, when the user has given it.
    tmi: Option<f64>,
}

/// The rates of the flat tax of `year`, as the user set them (PLAN-6 § 5.1).
pub(crate) fn flat_rates(conn: &Connection, year: i32) -> Result<Rates, AppError> {
    Ok(read_settings(conn, &Whose::Every, year)?.rates)
}

fn read_settings(conn: &Connection, whose: &Whose, year: i32) -> Result<Settings, AppError> {
    let number = |key: String| -> Result<Option<f64>, AppError> {
        Ok(repo::setting_get(conn, &key)?.and_then(|text| parse_number(&text)))
    };
    let defaults = Rates::default_for(year);
    // What was paid into a PEA before, and when it was opened, belong to one broker.
    let own = |key: &str| match whose.connection() {
        None | Some(TRADE_REPUBLIC_CONNECTION) => key.to_owned(),
        Some(connection) => format!("{key}:{connection}"),
    };
    Ok(Settings {
        rates: Rates {
            ir: number(format!("tax.rate_ir.{year}"))?.unwrap_or(defaults.ir),
            ps: number(format!("tax.rate_ps.{year}"))?.unwrap_or(defaults.ps),
        },
        prior_deposits: number(own("tax.pea_prior_deposits"))?.unwrap_or(0.0),
        open_date: repo::setting_get(conn, &own("tax.pea_open_date"))?
            .and_then(|text| text.trim().parse::<NaiveDate>().ok()),
        tmi: number("tax.tmi".to_owned())?.filter(|tmi| BRACKETS.contains(tmi)),
    })
}

/// The lines held now on one type of account, one per instrument, the biggest first.
fn held_on(account: &str, entries: &[Entry], prices: &PriceBoard) -> Vec<HeldLine> {
    let mut lines: BTreeMap<&str, (String, f64, f64, f64)> = BTreeMap::new();
    for entry in entries
        .iter()
        // Without a price, nothing can be said of a sale.
        .filter(|entry| entry.account_kind == account && entry.qty > 0.0 && !entry.unpriced)
    {
        let line = lines
            .entry(&entry.isin)
            .or_insert_with(|| (entry.name.clone(), 0.0, 0.0, 0.0));
        line.1 += entry.qty;
        line.2 += entry.value(prices);
        line.3 += entry.cost();
    }
    let mut held: Vec<HeldLine> = lines
        .into_iter()
        .map(|(isin, (name, qty, value, cost))| HeldLine {
            name,
            isin: isin.to_owned(),
            qty,
            value,
            pmp: cost / qty,
        })
        .collect();
    held.sort_by(|a, b| b.value.total_cmp(&a.value));
    held
}

struct Loaded {
    ops: Vec<Op>,
    entries: Vec<Entry>,
    closes: Closes,
    settings: Settings,
}

/// The daily closes of the crypto-currencies, which value what is held on the day of a sale.
fn crypto_closes(conn: &Connection, ops: &[Op]) -> Result<Closes, AppError> {
    let mut closes = Closes::new();
    for op in ops.iter().filter(|op| op.account == Account::Crypto) {
        if let Some(isin) = &op.isin {
            if !closes.contains_key(isin) {
                closes.insert(isin.clone(), repo::closes(conn, isin)?);
            }
        }
    }
    Ok(closes)
}

/// « Impôt restant estimé » of each calendar year from the first operation to this one, for
/// one type of account or all of them (PLAN-4 § 5.8).
pub(crate) fn taxes_left(
    conn: &Connection,
    whose: &Whose,
    account: Option<Account>,
    today: NaiveDate,
) -> Result<BTreeMap<i32, f64>, AppError> {
    let mut ops = repo::tax_operations(conn, whose)?;
    if let Some(account) = account {
        ops.retain(|op| op.account == account);
    }
    let Some(first) = ops.first().and_then(|op| paris_day(op.ts)) else {
        return Ok(BTreeMap::new());
    };
    let closes = crypto_closes(conn, &ops)?;
    let mut left = BTreeMap::new();
    for year in first.year()..=today.year() {
        let inputs = Inputs {
            year,
            today,
            rates: read_settings(conn, whose, year)?.rates,
            // Neither the PEA nor « Si je vendais » count in the tax of a year.
            pea: PeaInput {
                open_date: None,
                prior_deposits: 0.0,
                value: 0.0,
            },
            held: &[],
            closes: &closes,
        };
        left.insert(year, tax::estimate(&ops, &inputs).summary.tax_left);
    }
    Ok(left)
}

fn load(conn: &mut Connection, whose: &Whose, year: i32) -> Result<Loaded, AppError> {
    let ops = repo::tax_operations(conn, whose)?;
    let closes = crypto_closes(conn, &ops)?;
    Ok(Loaded {
        entries: read_entries(conn, whose)?,
        settings: read_settings(conn, whose, year)?,
        ops,
        closes,
    })
}

fn pea_value(entries: &[Entry], prices: &PriceBoard) -> f64 {
    entries
        .iter()
        .filter(|entry| entry.account_kind == "PEA")
        .map(|entry| entry.value(prices))
        .sum()
}

/// The estimate of a calendar year (§ 6.2), from the operations and the settings.
pub async fn compute(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    year: i32,
    today: NaiveDate,
) -> Result<TaxYear, AppError> {
    check_year(year)?;
    let loaded = db
        .call({
            let whose = whose.clone();
            move |conn| load(conn, &whose, year)
        })
        .await?;
    Ok(estimate_loaded(&loaded, prices, year, today))
}

fn estimate_loaded(loaded: &Loaded, prices: &PriceBoard, year: i32, today: NaiveDate) -> TaxYear {
    let pea_value = pea_value(&loaded.entries, prices);
    let held = held_on("CTO", &loaded.entries, prices);
    tax::estimate(
        &loaded.ops,
        &Inputs {
            year,
            today,
            rates: loaded.settings.rates,
            pea: PeaInput {
                open_date: loaded.settings.open_date,
                prior_deposits: loaded.settings.prior_deposits,
                value: pea_value,
            },
            held: &held,
            closes: &loaded.closes,
        },
    )
}

/// What the tax return of a year asks, once the year is over.
fn declared(tax: &TaxYear, year: i32, today: NaiveDate, broker: &str) -> Option<Declaration> {
    (year < today.year()).then(|| declaration::declare(tax, year).of_broker(broker))
}

/// What the screen shows: the estimate of the year, the comparison, the deadlines and, for a
/// finished year, the tax return. The comparison and the deadlines stay out of the export, and
/// all but the estimate out of what Claude reads.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxScreen {
    #[serde(flatten)]
    pub tax: TaxYear,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Comparison>,
    /// The year of today, whatever the year shown.
    pub current_year: i32,
    /// Losses that can no longer be used after the current year.
    pub expiring: f64,
    /// Until the five years of the PEA, while they are to come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pea_countdown: Option<Countdown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration: Option<Declaration>,
}

pub(crate) async fn screen(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    year: i32,
    today: NaiveDate,
) -> Result<TaxScreen, AppError> {
    check_year(year)?;
    let named = whose.clone();
    let broker = db.call(move |conn| repo::broker_name(conn, &named)).await?;
    let loaded = db
        .call({
            let whose = whose.clone();
            move |conn| load(conn, &whose, year)
        })
        .await?;
    let tax = estimate_loaded(&loaded, prices, year, today);
    let results = tax::results_by_year(&tax::cto_sales_all(&loaded.ops));
    Ok(TaxScreen {
        comparison: loaded
            .settings
            .tmi
            .map(|tmi| tax::compare(&tax.summary, tmi, tax.rates)),
        current_year: today.year(),
        expiring: tax::expiring(&results, today.year()),
        declaration: declared(&tax, year, today, &broker),
        pea_countdown: tax
            .pea
            .five_years
            .and_then(|day| tax::countdown(today, day)),
        tax,
    })
}

#[tauri::command]
pub async fn tax_year(
    state: State<'_, AppState>,
    connection: String,
    year: i32,
) -> Result<TaxScreen, AppError> {
    let whose = Whose::Of(connection);
    screen(&state.db, &whose, &state.prices, year, today()).await
}

// ---- The five years of the PEA (PLAN-4 § 5.9 c) ----

/// `true` on the day the plan turns five, the first time it is asked and never again.
pub async fn five_years_due(db: &Db, today: NaiveDate) -> Result<bool, AppError> {
    db.call(move |conn| {
        if repo::setting_get(conn, FIVE_YEARS_KEY)?.is_some() {
            return Ok(false);
        }
        let ops = repo::tax_operations(conn, &repo::Whose::Every)?;
        let settings = read_settings(conn, &repo::Whose::Every, today.year())?;
        let input = PeaInput {
            open_date: settings.open_date,
            prior_deposits: 0.0,
            value: 0.0,
        };
        let plan = tax::pea(&ops, &input, today, settings.rates);
        if plan.five_years != Some(today) {
            return Ok(false);
        }
        repo::setting_set(conn, FIVE_YEARS_KEY, "1")?;
        Ok(true)
    })
    .await
}

// ---- Simulations (PLAN-4 § 5.9 a) ----

/// What the user asks to simulate.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimRequest {
    Cto { isin: String, qty: f64, price: f64 },
    Crypto { isin: String, qty: f64, price: f64 },
    Pea { amount: f64 },
}

/// A line that can be sold.
#[derive(Debug, Serialize)]
pub struct SimLine {
    pub isin: String,
    pub name: String,
    pub qty: f64,
    /// Price now; zero when none is known.
    pub price: f64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimResult {
    Cto(CtoSimulation),
    Crypto(CryptoSimulation),
    Pea(PeaSimulation),
}

/// What can be sold now, and what the sale asked for would give.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Simulator {
    pub year: i32,
    pub rates: Rates,
    pub cto: Vec<SimLine>,
    pub crypto: Vec<SimLine>,
    pub pea_value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<SimResult>,
}

fn choices(held: &[HeldLine]) -> Vec<SimLine> {
    held.iter()
        .map(|line| SimLine {
            isin: line.isin.clone(),
            name: line.name.clone(),
            qty: line.qty,
            price: line.value / line.qty,
        })
        .collect()
}

/// The quantity asked, never more than what is held; `None` when there is nothing to sell.
fn sold<'a>(held: &'a [HeldLine], isin: &str, qty: f64, price: f64) -> Option<(&'a HeldLine, f64)> {
    let line = held.iter().find(|line| line.isin == isin)?;
    let valid = qty > 0.0 && qty.is_finite() && price >= 0.0 && price.is_finite();
    valid.then(|| (line, qty.min(line.qty)))
}

/// Nothing is written: a simulation only reads.
pub async fn simulate(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    request: Option<SimRequest>,
    today: NaiveDate,
) -> Result<Simulator, AppError> {
    let year = today.year();
    let loaded = db
        .call({
            let whose = whose.clone();
            move |conn| load(conn, &whose, year)
        })
        .await?;
    let rates = loaded.settings.rates;
    let cto = held_on("CTO", &loaded.entries, prices);
    let crypto = held_on("CRYPTO", &loaded.entries, prices);
    let plan = tax::pea(
        &loaded.ops,
        &PeaInput {
            open_date: loaded.settings.open_date,
            prior_deposits: loaded.settings.prior_deposits,
            value: pea_value(&loaded.entries, prices),
        },
        today,
        rates,
    );
    let result = request.and_then(|request| match request {
        SimRequest::Cto { isin, qty, price } => {
            let (line, qty) = sold(&cto, &isin, qty, price)?;
            let results = tax::results_by_year(&tax::cto_sales_all(&loaded.ops));
            Some(SimResult::Cto(tax::simulate_cto(
                &results, line, qty, price, year, rates,
            )))
        }
        SimRequest::Crypto { isin, qty, price } => {
            let (_, qty) = sold(&crypto, &isin, qty, price)?;
            let sales = tax::crypto_sales_all(&loaded.ops, &loaded.closes);
            Some(SimResult::Crypto(tax::simulate_crypto(
                &tax::crypto_year(&sales, year),
                tax::acquisition_left(&loaded.ops, &sales),
                &crypto,
                &isin,
                qty,
                price,
                rates,
            )))
        }
        SimRequest::Pea { amount } => (amount > 0.0 && amount.is_finite() && plan.value > 0.0)
            .then(|| SimResult::Pea(tax::simulate_pea(&plan, amount.min(plan.value), rates))),
    });
    Ok(Simulator {
        year,
        rates,
        cto: choices(&cto),
        crypto: choices(&crypto),
        pea_value: plan.value,
        result,
    })
}

#[tauri::command]
pub async fn tax_simulate(
    state: State<'_, AppState>,
    connection: String,
    request: Option<SimRequest>,
) -> Result<Simulator, AppError> {
    let whose = Whose::Of(connection);
    simulate(&state.db, &whose, &state.prices, request, today()).await
}

// ---- Export ----

/// `1234.5` gives `1234,50`.
fn money(value: f64) -> String {
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    format!("{value:.2}").replace('.', ",")
}

/// Up to eight decimals, without the zeros at the end.
fn quantity(value: f64) -> String {
    let text = format!("{value:.8}");
    text.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

fn date(day: NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

fn field(text: &str) -> String {
    if text.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn line(fields: &[String]) -> String {
    let fields: Vec<String> = fields.iter().map(|text| field(text)).collect();
    format!("{}{LINE_END}", fields.join(";"))
}

fn texts(fields: &[&str]) -> Vec<String> {
    fields.iter().map(|text| (*text).to_owned()).collect()
}

/// The last block of the file: the tax return of a finished year.
fn export_declaration(declaration: &Declaration) -> String {
    let mut text = String::new();
    let mut push = |fields: Vec<String>| text.push_str(&line(&fields));
    push(vec![format!("Pour ta déclaration {}", declaration.year)]);
    push(texts(&[declaration.intro.as_str()]));
    if let Some(warning) = declaration.other_year {
        push(texts(&[warning]));
    }
    if declaration.boxes.is_empty() {
        push(vec![format!(
            "Aucune case des formulaires 2042 et 2042-C d'après les opérations de {}.",
            declaration.year
        )]);
    } else {
        push(texts(&[
            "Case",
            "Formulaire",
            "Libellé officiel",
            "Ce qu'elle contient",
            "Montant",
        ]));
    }
    for found in &declaration.boxes {
        let mut fields = texts(&[found.case, found.form, found.label, found.content]);
        fields.push(found.amount.map(money).unwrap_or_default());
        push(fields);
    }
    if let Some(withheld) = declaration.withheld {
        push(vec![
            format!(
                "Impôts retenus sur tes dividendes du CTO et tes intérêts (nature non précisée par {})",
                declaration.broker
            ),
            money(withheld),
        ]);
    }
    if let Some(form) = &declaration.form2086 {
        push(Vec::new());
        push(texts(&["Formulaire 2086"]));
        if let Some(note) = form.note {
            push(texts(&[note]));
        }
        let mut head = texts(&["Ligne", "Libellé"]);
        head.extend(
            form.sales
                .iter()
                .enumerate()
                .map(|(index, sale)| format!("Cession {} ({})", index + 1, sale.name)),
        );
        push(head);
        let mut dates = texts(&["211", form.date_label]);
        dates.extend(form.sales.iter().map(|sale| date(sale.day)));
        push(dates);
        for found in &form.lines {
            let mut fields = texts(&[found.number, found.label]);
            fields.extend(found.values.iter().map(|value| money(*value)));
            push(fields);
        }
        for total in &form.totals {
            let mut fields = texts(&[total.number, total.label]);
            fields.push(money(total.amount));
            push(fields);
        }
    }
    if let Some(form) = &declaration.form2074 {
        push(Vec::new());
        push(texts(&["Formulaire 2074"]));
        push(texts(&["Ligne", "Libellé", "Année d'origine", "Montant"]));
        for found in &form.lines {
            let year = found.year.map(|year| year.to_string()).unwrap_or_default();
            push(vec![
                found.number.to_owned(),
                found.label.clone(),
                year,
                money(found.amount),
            ]);
        }
        push(texts(&[form.note]));
    }
    push(Vec::new());
    push(texts(&[declaration.reminder]));
    text
}

/// The four blocks of the file, with the columns of the tables of the screen, then the tax
/// return when the year is over.
fn export_text(tax: &TaxYear, year: i32, declaration: Option<&Declaration>) -> String {
    let mut text = String::from(BOM);
    let mut push = |fields: Vec<String>| text.push_str(&line(&fields));

    push(texts(&["Ventes du CTO"]));
    push(texts(&[
        "Date",
        "Titre",
        "Quantité",
        "Prix de cession net",
        "Prix moyen pondéré",
        "Prix de revient des titres vendus",
        "Plus ou moins-value",
    ]));
    if tax.cto_sales.is_empty() {
        push(vec![format!("Aucune vente sur le CTO en {year}.")]);
    }
    for sale in &tax.cto_sales {
        push(vec![
            date(sale.day),
            sale.name.clone(),
            quantity(sale.qty),
            money(sale.proceeds),
            money(sale.pmp),
            money(sale.cost),
            money(sale.gain),
        ]);
    }
    if !tax.cto_sales.is_empty() {
        let mut total = vec![format!("Total {year}")];
        total.extend(std::iter::repeat_n(String::new(), 5));
        total.push(money(tax.summary.cto_net));
        push(total);
    }

    text.push_str(LINE_END);
    let mut push = |fields: Vec<String>| text.push_str(&line(&fields));
    push(texts(&["Cessions de crypto-monnaies"]));
    push(texts(&[
        "Date",
        "Actif",
        "Prix de cession net",
        "Valeur globale du portefeuille",
        "Prix total d'acquisition avant",
        "Part imputée",
        "Plus ou moins-value",
    ]));
    if tax.crypto_sales.is_empty() {
        push(vec![format!("Aucune cession de crypto-monnaie en {year}.")]);
    }
    for sale in &tax.crypto_sales {
        push(vec![
            date(sale.day),
            sale.name.clone(),
            money(sale.proceeds),
            money(sale.portfolio_value),
            money(sale.acquisition_before),
            money(sale.part),
            money(sale.gain),
        ]);
    }
    if !tax.crypto_sales.is_empty() {
        let exempt = if tax.summary.crypto_exempt {
            " : cessions de l'année <= 305 €, exonéré"
        } else {
            ""
        };
        let mut total = vec![format!("Total {year}{exempt}")];
        total.extend(std::iter::repeat_n(String::new(), 5));
        total.push(money(tax.summary.crypto_gain));
        push(total);
    }

    text.push_str(LINE_END);
    let mut push = |fields: Vec<String>| text.push_str(&line(&fields));
    push(texts(&["Dividendes et intérêts"]));
    push(texts(&["Origine", "Brut", "Impôts retenus", "Net reçu"]));
    if tax.income.is_empty() {
        push(vec![format!("Aucun dividende ni intérêt en {year}.")]);
    }
    for income in &tax.income {
        push(vec![
            income.label.to_owned(),
            money(income.gross),
            money(income.withheld),
            money(income.net),
        ]);
    }

    text.push_str(LINE_END);
    let mut push = |fields: Vec<String>| text.push_str(&line(&fields));
    let summary = &tax.summary;
    push(texts(&["Résumé"]));
    push(texts(&["Libellé", "Valeur"]));
    let crypto = if summary.crypto_exempt {
        "Exonérées".to_owned()
    } else {
        money(summary.crypto_net)
    };
    for (label, value) in [
        ("Plus-values nettes du CTO", money(summary.cto_net)),
        ("Plus-values crypto", crypto),
        (
            "Dividendes bruts imposables (CTO)",
            money(summary.dividends_gross),
        ),
        ("Intérêts bruts", money(summary.interest_gross)),
        (
            "Moins-values des années passées imputées",
            money(summary.carry_used),
        ),
        ("Base imposable", money(summary.base)),
        ("Impôts déjà retenus", money(summary.withheld)),
        ("Impôt restant estimé", money(summary.tax_left)),
        ("Impôt sur le revenu (%)", money(tax.rates.ir)),
        ("Prélèvements sociaux (%)", money(tax.rates.ps)),
    ] {
        push(vec![label.to_owned(), value]);
    }
    if let Some(declaration) = declaration {
        text.push_str(LINE_END);
        text.push_str(&export_declaration(declaration));
    }
    text
}

/// Name of the file of a year; the one of another broker than Trade Republic says whose it is.
fn export_name(whose: &Whose, year: i32) -> String {
    let broker: String = whose
        .connection()
        .filter(|connection| *connection != TRADE_REPUBLIC_CONNECTION)
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    if broker.is_empty() {
        format!("fiscalite-{year}.csv")
    } else {
        format!("fiscalite-{broker}-{year}.csv")
    }
}

/// Writes the file of a year in `dir`, replacing an older one.
fn write_export(
    dir: &Path,
    whose: &Whose,
    year: i32,
    tax: &TaxYear,
    declaration: Option<&Declaration>,
) -> Result<PathBuf, AppError> {
    let write = || -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(export_name(whose, year));
        std::fs::write(&path, export_text(tax, year, declaration))?;
        Ok(path)
    };
    write().map_err(|error| {
        AppError::Invalid(format!("Impossible d'enregistrer le fichier : {error}"))
    })
}

fn export_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .document_dir()
        .map(|dir| dir.join(EXPORT_DIR))
        .map_err(|error| AppError::Invalid(format!("Dossier Documents introuvable : {error}")))
}

#[tauri::command]
pub async fn tax_export(
    app: AppHandle,
    state: State<'_, AppState>,
    connection: String,
    year: i32,
) -> Result<String, AppError> {
    let whose = Whose::Of(connection);
    let today = today();
    let tax = compute(&state.db, &whose, &state.prices, year, today).await?;
    let named = whose.clone();
    let broker = state
        .db
        .call(move |conn| repo::broker_name(conn, &named))
        .await?;
    let declaration = declared(&tax, year, today, &broker);
    let path = write_export(&export_dir(&app)?, &whose, year, &tax, declaration.as_ref())?;
    Ok(path.display().to_string())
}

/// The path, if it is the folder of the application or something inside it.
fn inside_export_dir(dir: &Path, path: &Path) -> Result<PathBuf, AppError> {
    let refused =
        || AppError::Invalid("Seul un fichier créé par l'application peut être ouvert.".into());
    let base = std::fs::canonicalize(dir).map_err(|_| refused())?;
    let target = std::fs::canonicalize(path).map_err(|_| refused())?;
    if target.starts_with(&base) {
        Ok(target)
    } else {
        Err(refused())
    }
}

/// Shows a file or the folder written by the application in the file explorer.
#[tauri::command]
pub fn open_folder(app: AppHandle, path: String) -> Result<(), AppError> {
    let allowed = inside_export_dir(&export_dir(&app)?, Path::new(&path))?;
    app.opener()
        .reveal_item_in_dir(allowed)
        .map_err(|error| AppError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::model::BrokerOperation;
    use crate::domain::classify::Kind;
    use crate::domain::perf::end_of_day;

    const ISIN: &str = "US0378331005";

    #[tokio::test]
    async fn what_was_paid_before_into_a_pea_belongs_to_its_broker() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            repo::setting_set(conn, "tax.pea_prior_deposits", "1500")?;
            repo::setting_set(conn, "tax.pea_prior_deposits:xtb", "20")?;
            repo::setting_set(conn, "tax.pea_open_date", "2020-01-02")?;
            let of = |connection| read_settings(conn, &Whose::of(connection), 2026);
            assert_eq!(of("tr")?.prior_deposits, 1500.0);
            assert_eq!(of("xtb")?.prior_deposits, 20.0);
            assert_eq!(of("xtb")?.open_date, None);
            assert_eq!(of("tr")?.open_date, Some(day(2020, 1, 2)));
            Ok(())
        })
        .await
        .unwrap();
    }

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    fn operation(id: &str, account: &str, ts: i64, kind: Kind, tr_type: &str) -> BrokerOperation {
        BrokerOperation {
            quantity: Some(10.0),
            amount: 1000.0,
            ..BrokerOperation::sample(id, account, ts, kind, tr_type).on(Some(ISIN))
        }
    }

    /// A CTO that bought 10 shares for 1001 and sold 4 for 520, and a PEA with a deposit.
    async fn database() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            let at = |month, number| end_of_day(day(2026, month, number)) - 3600;
            let mut buy = operation("1", "CTO1", at(1, 12), Kind::Buy, "BUY");
            buy.amount = 1001.0;
            let mut sale = operation("2", "CTO1", at(3, 10), Kind::Sell, "SELL");
            sale.quantity = Some(4.0);
            sale.amount = 520.0;
            let mut dividend = operation("3", "CTO1", at(4, 1), Kind::Dividend, "DIVIDEND");
            dividend.amount = 6.43;
            dividend.tax = 3.77;
            let mut deposit = operation("4", "PEA1", at(1, 3), Kind::Ignore, "TRANSFER_IN");
            deposit.instrument = None;
            deposit.quantity = None;
            deposit.amount = 2000.0;
            let mut interest = operation("5", "PEA1", at(5, 1), Kind::Ignore, "INTEREST_PAYMENT");
            interest.instrument = None;
            interest.quantity = None;
            interest.amount = 0.5;
            repo::account_upsert(conn, "PEA1", "PEA", "PEA")?;
            repo::account_upsert(conn, "CTO1", "CTO", "CTO")?;
            repo::instrument_seed(conn, ISIN, "Apple", "STOCK")?;
            repo::transactions_upsert(conn, &[buy, sale, dividend, deposit, interest])?;
            repo::closes_upsert(conn, ISIN, &[("2026-03-10".to_owned(), 130.0)])?;
            repo::positions_replace(
                conn,
                &["PEA1".to_owned(), "CTO1".to_owned()],
                &[("CTO1".to_owned(), ISIN.to_owned(), 6.0)],
                1,
            )
        })
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn answers_for_each_year() {
        let db = database().await;
        let prices = PriceBoard::default();
        for year in [2024, 2025, 2026] {
            let result = compute(&db, &Whose::Every, &prices, year, day(2026, 11, 30))
                .await
                .unwrap();
            assert_eq!(result.years, [2026]);
            assert_eq!(result.cto_sales.len(), usize::from(year == 2026));
        }
        let result = compute(&db, &Whose::Every, &prices, 2026, day(2026, 11, 30))
            .await
            .unwrap();
        // Bought at 100.10, sold 4 for 520: 520 - 400.40.
        assert!((result.summary.cto_net - 119.60).abs() < 1e-6);
        assert!((result.cto_sales[0].pmp - 100.10).abs() < 1e-9);
        // Dividend: 6.43 net, 3.77 withheld.
        let labels: Vec<&str> = result.income.iter().map(|line| line.label).collect();
        assert_eq!(labels, ["Dividendes du CTO", "Intérêts des espèces"]);
        assert!((result.income[0].gross - 10.20).abs() < 1e-9);
        // The 6 shares left are worth 6 x 130.
        assert_eq!(result.what_if.lines.len(), 1);
        assert!((result.what_if.lines[0].value - 780.0).abs() < 1e-6);
        assert!((result.what_if.lines[0].latent - (780.0 - 600.6)).abs() < 1e-6);
        assert!((result.pea.deposits - 2000.0).abs() < 1e-9);
        assert_eq!(result.pea.opened, Some(day(2026, 1, 3)));
        assert_eq!(result.rates.ps, 18.6);
        assert!(
            compute(&db, &Whose::Every, &prices, 1900, day(2026, 11, 30))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn simulates_without_changing_anything() {
        let db = database().await;
        let prices = PriceBoard::default();
        let at = day(2026, 11, 30);
        let asked = |request| simulate(&db, &Whose::Every, &prices, request, at);
        let empty = asked(None).await.unwrap();
        assert!(empty.result.is_none() && empty.crypto.is_empty());
        // 6 shares left, worth 130 each; nothing on the PEA but its cash.
        assert_eq!(empty.cto.len(), 1);
        assert!((empty.cto[0].qty - 6.0).abs() < 1e-9);
        assert!((empty.cto[0].price - 130.0).abs() < 1e-9);
        assert_eq!(empty.pea_value, 0.0);
        // More than held is brought back to what is held.
        let request = SimRequest::Cto {
            isin: ISIN.to_owned(),
            qty: 50.0,
            price: 130.0,
        };
        let Some(SimResult::Cto(sale)) = asked(Some(request)).await.unwrap().result else {
            panic!("a sale of the CTO");
        };
        assert!((sale.proceeds - 780.0).abs() < 1e-6);
        // 119.60 already realised this year, 780 - 600.60 more.
        assert!((sale.realized - 119.60).abs() < 1e-6);
        assert!((sale.extra_tax - 179.40 * 0.314).abs() < 1e-6, "{sale:?}");
        for nothing in [
            SimRequest::Pea { amount: 100.0 },
            SimRequest::Cto {
                isin: ISIN.to_owned(),
                qty: 0.0,
                price: 130.0,
            },
            SimRequest::Crypto {
                isin: ISIN.to_owned(),
                qty: 1.0,
                price: 1.0,
            },
        ] {
            assert!(asked(Some(nothing)).await.unwrap().result.is_none());
        }
        let after = compute(&db, &Whose::Every, &prices, 2026, at)
            .await
            .unwrap();
        assert_eq!(after.cto_sales.len(), 1);
    }

    #[tokio::test]
    async fn the_settings_change_the_rates_and_the_plan() {
        let db = database().await;
        db.call(|conn| {
            repo::setting_set(conn, "tax.rate_ir.2026", "10,5")?;
            repo::setting_set(conn, "tax.rate_ps.2026", "not a number")?;
            repo::setting_set(conn, "tax.pea_prior_deposits", "1500")?;
            repo::setting_set(conn, "tax.pea_open_date", "2019-06-01")
        })
        .await
        .unwrap();
        let result = compute(
            &db,
            &Whose::Every,
            &PriceBoard::default(),
            2026,
            day(2026, 11, 30),
        )
        .await
        .unwrap();
        assert_eq!(result.rates.ir, 10.5);
        // The text is not a number: the default stays.
        assert_eq!(result.rates.ps, 18.6);
        assert!((result.pea.deposits - 3500.0).abs() < 1e-9);
        assert_eq!(result.pea.opened, Some(day(2019, 6, 1)));
        assert!(!result.pea.before_five_years);
    }

    #[tokio::test]
    async fn adds_the_comparison_and_the_deadlines_for_the_screen() {
        let db = database().await;
        let prices = PriceBoard::default();
        let at = day(2026, 11, 30);
        let shown = screen(&db, &Whose::Every, &prices, 2026, at).await.unwrap();
        assert!(shown.comparison.is_none());
        assert_eq!(shown.current_year, 2026);
        assert_eq!(shown.expiring, 0.0);
        // Opened on 2026-01-03: five years on 2031-01-03.
        let left = shown.pea_countdown.unwrap();
        assert_eq!((left.years, left.months, left.days), (4, 1, 4));
        db.call(|conn| repo::setting_set(conn, "tax.tmi", "30"))
            .await
            .unwrap();
        let shown = screen(&db, &Whose::Every, &prices, 2026, at).await.unwrap();
        let comparison = shown.comparison.unwrap();
        assert_eq!(comparison.tmi, 30.0);
        // 119.60 of gain, 10.20 of dividends and 0.50 of interest.
        assert!((comparison.pfu - 130.30 * 0.314).abs() < 1e-6);
        let scale = (119.60 + 6.12 + 0.50) * 0.30 + 130.30 * 0.186;
        assert!((comparison.scale - scale).abs() < 1e-6);
        // Not a marginal rate of the scale.
        db.call(|conn| repo::setting_set(conn, "tax.tmi", "25"))
            .await
            .unwrap();
        assert!(screen(&db, &Whose::Every, &prices, 2026, at)
            .await
            .unwrap()
            .comparison
            .is_none());
    }

    #[tokio::test]
    async fn tells_of_the_five_years_of_the_pea_once_only() {
        let db = database().await;
        let today = day(2026, 11, 30);
        let opened = |date: &'static str| {
            db.call(move |conn| repo::setting_set(conn, "tax.pea_open_date", date))
        };
        // The plan of the operations is far from five years.
        assert!(!five_years_due(&db, today).await.unwrap());
        // The day before, and the day after.
        opened("2021-12-01").await.unwrap();
        assert!(!five_years_due(&db, today).await.unwrap());
        opened("2021-11-29").await.unwrap();
        assert!(!five_years_due(&db, today).await.unwrap());
        opened("2021-11-30").await.unwrap();
        assert!(five_years_due(&db, today).await.unwrap());
        assert!(!five_years_due(&db, today).await.unwrap());
        // Not again, even for another date.
        opened("2021-12-01").await.unwrap();
        assert!(!five_years_due(&db, day(2026, 12, 1)).await.unwrap());
    }

    #[tokio::test]
    async fn the_export_starts_with_the_bom_and_has_the_four_blocks() {
        let db = database().await;
        let result = compute(
            &db,
            &Whose::Every,
            &PriceBoard::default(),
            2026,
            day(2026, 11, 30),
        )
        .await
        .unwrap();
        let dir = std::env::temp_dir().join(format!("mon-suivi-export-{}", std::process::id()));
        let path = write_export(&dir, &Whose::of("tr"), 2026, &result, None).unwrap();
        assert_eq!(path.file_name().unwrap(), "fiscalite-2026.csv");
        // Another broker does not replace the file; nothing it is called leaves the folder.
        assert_eq!(
            export_name(&Whose::of("xtb"), 2026),
            "fiscalite-xtb-2026.csv"
        );
        assert_eq!(
            export_name(&Whose::of("../x"), 2026),
            "fiscalite-x-2026.csv"
        );
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes[..3], [0xEF, 0xBB, 0xBF]);
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.starts_with("Ventes du CTO\r\n"));
        for title in [
            "Ventes du CTO",
            "Cessions de crypto-monnaies",
            "Dividendes et intérêts",
            "Résumé",
        ] {
            assert!(text.contains(&format!("{title}\r\n")), "{title}");
        }
        // Dates and decimals as in France, `;` between the columns.
        assert!(text.contains("10/03/2026;Apple;4;520,00;100,10;400,40;119,60\r\n"));
        assert!(text.contains("Total 2026;;;;;;119,60\r\n"));
        assert!(text.contains("Dividendes du CTO;10,20;3,77;6,43\r\n"));
        assert!(text.contains("Aucune cession de crypto-monnaie en 2026.\r\n"));
        // A second export replaces the file.
        write_export(&dir, &Whose::of("tr"), 2026, &result, None).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        // Only what is inside the folder may be shown.
        assert!(inside_export_dir(&dir, &path).is_ok());
        assert!(inside_export_dir(&dir, &dir).is_ok());
        assert!(inside_export_dir(&dir, &dir.join("absent.csv")).is_err());
        assert!(inside_export_dir(&dir, &std::env::temp_dir()).is_err());
        assert!(inside_export_dir(&dir, &dir.join("..")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn adds_the_tax_return_of_a_finished_year_only() {
        let db = database().await;
        let prices = PriceBoard::default();
        let during = screen(&db, &Whose::Every, &prices, 2026, day(2026, 12, 31))
            .await
            .unwrap();
        assert!(during.declaration.is_none());
        assert!(!export_text(&during.tax, 2026, None).contains("déclaration"));
        let after = screen(&db, &Whose::Every, &prices, 2026, day(2027, 1, 1))
            .await
            .unwrap();
        let declaration = after.declaration.unwrap();
        let text = export_text(&after.tax, 2026, Some(&declaration));
        // Last block of the file.
        let block = &text[text.find("Pour ta déclaration 2026\r\n").unwrap()..];
        assert!(text.find("Résumé\r\n").unwrap() < text.len() - block.len());
        assert!(block.contains(
            "2DC;2042;Revenus des actions et parts (abattement de 40 % si option barème);Dividendes bruts du CTO, jamais ceux du PEA;10,20\r\n"
        ));
        assert!(block.contains(";À reprendre de l'IFU;\r\n"));
        assert!(block.contains("3VG;2042-C;"));
        assert!(block.contains(";119,60\r\n"));
        assert!(block.contains("case 8UU"));
        assert!(!block.contains("Formulaire 2086") && !block.contains("Formulaire 2074"));
    }

    #[test]
    fn formats_numbers_and_fields() {
        assert_eq!(money(1234.5), "1234,50");
        assert_eq!(money(-0.001), "0,00");
        assert_eq!(money(-12.345), "-12,35");
        assert_eq!(quantity(0.5), "0,5");
        assert_eq!(quantity(10.0), "10");
        assert_eq!(quantity(0.12345678), "0,12345678");
        assert_eq!(field("A;B"), "\"A;B\"");
        assert_eq!(field("Dit \"oui\""), "\"Dit \"\"oui\"\"\"");
        assert_eq!(parse_number(" 12,8 "), Some(12.8));
        assert_eq!(parse_number("-1"), None);
        assert_eq!(parse_number(""), None);
    }
}
