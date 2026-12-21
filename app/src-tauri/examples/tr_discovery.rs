//! Saves one anonymised answer of each Trade Republic request into `docs/tr-releves`.
//!
//! Les relevés contiennent des données personnelles : ils restent dans `docs/tr-releves`, jamais
//! commités. Seule une copie rendue fictive peut aller dans `docs/tr-samples`.
//!
//! Uses the credentials saved by the application. Close the application first: both
//! would refresh the same session.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Days, Utc};
use chrono_tz::Europe::Paris;
use reqwest_cookie_store::CookieStoreMutex;
use serde_json::{json, Map, Value};
use tokio::time::{sleep, timeout};

use mon_suivi_lib::db::{repo, Db};
use mon_suivi_lib::error::{AppError, ErrorLog};
use mon_suivi_lib::secrets;
use mon_suivi_lib::state::{ConnectionState, APP_DIR_NAME};
use mon_suivi_lib::tr::auth::TrSession;
use mon_suivi_lib::tr::topics;
use mon_suivi_lib::tr::ws::{Channel, Kind};

const FALLBACK_FRENCH_STOCK: &str = "FR0000120271";
const FALLBACK_US_STOCK: &str = "US0378331005";
const FALLBACK_BITCOIN: &str = "XF000BTC0017";
const CSV_LINES_KEPT: usize = 30;
const TIMELINE_PAGES: usize = 20;
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
const EXPORT_CHECKS: usize = 60;
const MASK: &str = "XXX";
/// Keys and columns whose value is always removed.
const PERSONAL_WORDS: [&str; 11] = [
    "iban",
    "firstname",
    "lastname",
    "fullname",
    "phone",
    "email",
    "address",
    "birth",
    "taxid",
    "customerid",
    "counterparty",
];
const SECRET_WORDS: [&str; 2] = ["token", "cookie"];
/// Samples describing the account holder, where any name is a person's.
const ACCOUNT_SAMPLES: [&str; 3] = ["account", "accountPairs", "relationships"];
const ACCOUNT_SAMPLE_WORDS: [&str; 7] = [
    "name",
    "street",
    "city",
    "zip",
    "postal",
    "bic",
    "nationality",
];
/// Operations whose label may name another person or a shop.
const OTHER_PARTY_WORDS: [&str; 7] = [
    "transfer", "payment", "bank", "card", "p2p", "gift", "referral",
];
/// Marks of a link that gives access to a document by itself.
const SIGNED_LINK_MARKS: [&str; 4] = ["x-amz-", "token=", "signature=", "apikey="];
const BUY_EVENTS: [&str; 6] = [
    "ORDER_EXECUTED",
    "SAVINGS_PLAN_EXECUTED",
    "SAVINGS_PLAN_INVOICE_CREATED",
    "TRADE_INVOICE",
    "TRADING_SAVINGSPLAN_EXECUTED",
    "TRADING_TRADE_EXECUTED",
];

type Samples = BTreeMap<String, Value>;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let data_dir = PathBuf::from(std::env::var("APPDATA")?).join(APP_DIR_NAME);
    std::fs::create_dir_all(&data_dir)?;
    let db = Db::open(&data_dir.join("mon-suivi.db"))?;
    let errors = ErrorLog::new(db.clone(), || {});
    let cookies = Arc::new(CookieStoreMutex::default());
    let http = reqwest::Client::builder()
        .cookie_provider(Arc::clone(&cookies))
        .timeout(Duration::from_secs(30))
        .build()?;
    let session = Arc::new(TrSession::new(http, cookies, db.clone(), errors.clone()));
    connect(&session).await?;
    println!("connected");

    if std::env::args()
        .skip(1)
        .any(|argument| argument == "etape2")
    {
        return step_two(&db, &session, &errors).await;
    }
    if std::env::args()
        .skip(1)
        .any(|argument| argument == "composition")
    {
        return compositions(&db, &session, &errors).await;
    }

    let main_channel = Channel::open(Kind::Main, Arc::clone(&session), errors.clone());
    let history = Channel::open(Kind::History, Arc::clone(&session), errors.clone());
    let mut samples = Samples::new();

    let pairs = keep(
        &mut samples,
        "accountPairs",
        text_error(topics::account_pairs(&main_channel).await),
    );
    let relationships = keep(
        &mut samples,
        "relationships",
        topics::relationships(&session).await.map_err(|e| e.code()),
    );
    let account = keep(
        &mut samples,
        "account",
        topics::account(&session).await.map_err(|e| e.code()),
    );

    let accounts = account_numbers(&[&pairs, &relationships, &account]);
    println!("securities accounts found: {}", accounts.securities.len());
    let mut held: Vec<(String, bool)> = Vec::new();
    for (index, number) in accounts.securities.iter().enumerate() {
        let name = format!("compactPortfolioByType-ACC{}", index + 1);
        let portfolio = keep(
            &mut samples,
            &name,
            text_error(topics::compact_portfolio_by_type(&main_channel, number).await),
        );
        let pea = is_pea_account(&pairs, number) || is_pea_account(&relationships, number);
        let isins = isins_in(&portfolio);
        println!("{name}: {} instruments, PEA guess: {pea}", isins.len());
        held.extend(isins.into_iter().map(|isin| (isin, pea)));
    }

    let total = keep(
        &mut samples,
        "neonSearch-total",
        text_error(topics::neon_search(&main_channel, "total").await),
    );
    let bitcoin = keep(
        &mut samples,
        "neonSearch-bitcoin",
        text_error(topics::neon_search(&main_channel, "bitcoin").await),
    );
    println!(
        "search results: total {}, bitcoin {}",
        isins_in(&total).len(),
        isins_in(&bitcoin).len()
    );
    keep(
        &mut samples,
        "neonSearchTags",
        text_error(topics::neon_search_tags(&main_channel).await),
    );
    keep(
        &mut samples,
        "watchlist",
        text_error(topics::watchlist(&main_channel).await),
    );

    // French stock from the PEA first, American stock from the other account first.
    let french = pick(&main_channel, &candidates(&held, "FR", true), "stock")
        .await
        .unwrap_or_else(|| FALLBACK_FRENCH_STOCK.into());
    let american = pick(&main_channel, &candidates(&held, "US", false), "stock")
        .await
        .unwrap_or_else(|| FALLBACK_US_STOCK.into());
    let crypto = candidates(&held, "XF", false)
        .into_iter()
        .chain(
            isins_in(&bitcoin)
                .into_iter()
                .filter(|i| i.starts_with("XF")),
        )
        .next()
        .unwrap_or_else(|| FALLBACK_BITCOIN.into());

    for (label, isin) in [("fr", &french), ("us", &american), ("crypto", &crypto)] {
        let held_here = held.iter().any(|(other, _)| other == isin);
        println!("sample {label}: {isin} (held: {held_here})");
        let instrument = keep(
            &mut samples,
            &format!("instrument-{label}"),
            text_error(topics::instrument(&main_channel, isin).await),
        );
        keep(
            &mut samples,
            &format!("instrumentSuitability-{label}"),
            text_error(topics::instrument_suitability(&main_channel, isin).await),
        );
        let exchange = exchange_of(&instrument);
        let mut ticker = topics::ticker(&main_channel, isin, &exchange);
        let answer = match timeout(ANSWER_TIMEOUT, ticker.next()).await {
            Ok(Some(answer)) => text_error(answer),
            Ok(None) => Err("subscription ended".into()),
            Err(_) => Err("no answer".into()),
        };
        keep(&mut samples, &format!("ticker-{label}"), answer);
        if label == "fr" {
            keep(
                &mut samples,
                "aggregateHistoryLight",
                text_error(topics::aggregate_history_light(&history, isin, &exchange).await),
            );
        }
    }

    timeline(&main_channel, &mut samples).await;
    let csv = export(&session, &db, &mut samples).await?;

    main_channel.close();
    history.close();

    let mut personal = Vec::new();
    if let Some(credentials) = secrets::load_credentials()? {
        if let Some(national) = credentials.phone.strip_prefix("+33") {
            personal.push(format!("0{national}"));
        }
        personal.push(credentials.phone);
    }
    let anonymizer = Anonymizer::new(&samples, csv.as_deref(), accounts, personal)?;
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-releves");
    std::fs::create_dir_all(&directory)?;
    for (name, mut value) in samples {
        let describes_holder = ACCOUNT_SAMPLES.contains(&name.as_str());
        anonymizer.json(&mut value, describes_holder);
        let text = serde_json::to_string_pretty(&value)?;
        std::fs::write(directory.join(format!("{name}.json")), text + "\n")?;
        println!("written: {name}.json");
    }
    if let Some(csv) = csv {
        std::fs::write(directory.join("export.csv"), anonymizer.csv(&csv)?)?;
        println!("written: export.csv");
    }
    Ok(())
}

/// Instruments sampled for the instrument sheet: the first held one of each kind, else a known one.
struct SheetTargets {
    french: String,
    american: String,
    etf: String,
    crypto: String,
}

const FALLBACK_ETF: &str = "IE00B4L5Y983";

/// Reads which instruments are held from the local database: no request is needed for that.
async fn sheet_targets(db: &Db) -> Result<SheetTargets, AppError> {
    db.call(|conn| {
        let held = repo::held(conn, &repo::Whose::of("tr"))?;
        let mut french = Vec::new();
        let mut american = Vec::new();
        let mut etf = Vec::new();
        let mut crypto = Vec::new();
        for row in held {
            let kind = repo::instrument_get(conn, &row.isin)?.map(|instrument| instrument.kind);
            let bucket = match kind.as_deref() {
                Some("STOCK") if row.isin.starts_with("FR") => Some(&mut french),
                Some("STOCK") if row.isin.starts_with("US") => Some(&mut american),
                Some("ETF") => Some(&mut etf),
                Some("CRYPTO") => Some(&mut crypto),
                _ => None,
            };
            if let Some(bucket) = bucket {
                // French stocks of the PEA and American stocks of the other account come first.
                let preferred = (row.account_kind == "PEA") == row.isin.starts_with("FR");
                if preferred {
                    bucket.insert(0, row.isin);
                } else {
                    bucket.push(row.isin);
                }
            }
        }
        let first = |list: Vec<String>, fallback: &str| {
            list.into_iter().next().unwrap_or_else(|| fallback.into())
        };
        Ok(SheetTargets {
            french: first(french, FALLBACK_FRENCH_STOCK),
            american: first(american, FALLBACK_US_STOCK),
            etf: first(etf, FALLBACK_ETF),
            crypto: first(crypto, FALLBACK_BITCOIN),
        })
    })
    .await
}

/// Asks once, with a time limit; a failure is kept in place of the answer.
async fn ask(
    samples: &mut Samples,
    name: &str,
    request: impl std::future::Future<Output = Result<Value, AppError>>,
) {
    let answer = match timeout(ANSWER_TIMEOUT, request).await {
        Ok(answer) => text_error(answer),
        Err(_) => Err("no answer".into()),
    };
    keep(samples, name, answer);
}

/// Step 2 of the plan: the instrument sheet requests, nothing else.
async fn step_two(
    db: &Db,
    session: &Arc<TrSession>,
    errors: &ErrorLog,
) -> Result<(), Box<dyn Error>> {
    let targets = sheet_targets(db).await?;
    let main_channel = Channel::open(Kind::Main, Arc::clone(session), errors.clone());
    let mut samples = Samples::new();
    for (label, isin) in [
        ("fr", &targets.french),
        ("us", &targets.american),
        ("etf", &targets.etf),
        ("crypto", &targets.crypto),
    ] {
        println!("sample {label}: {isin}");
        ask(
            &mut samples,
            &format!("stockDetails-{label}"),
            topics::stock_details(&main_channel, isin),
        )
        .await;
    }
    for (label, isin) in [("fr", &targets.french), ("us", &targets.american)] {
        ask(
            &mut samples,
            &format!("neonNews-{label}"),
            topics::neon_news(&main_channel, isin),
        )
        .await;
    }
    ask(
        &mut samples,
        "instrument-etf",
        topics::instrument(&main_channel, &targets.etf),
    )
    .await;
    main_channel.close();

    let mut accounts = Accounts::default();
    for (id, kind) in db.call(|conn| repo::accounts(conn)).await? {
        if kind != "CRYPTO" {
            push_unique(&mut accounts.securities, &id);
        }
    }
    let mut personal = Vec::new();
    if let Some(credentials) = secrets::load_credentials()? {
        if let Some(national) = credentials.phone.strip_prefix("+33") {
            personal.push(format!("0{national}"));
        }
        personal.push(credentials.phone);
    }
    let anonymizer = Anonymizer::new(&samples, None, accounts, personal)?;
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-releves");
    std::fs::create_dir_all(&directory)?;
    for (name, mut value) in samples {
        anonymizer.json(&mut value, false);
        let text = serde_json::to_string_pretty(&value)?;
        std::fs::write(directory.join(format!("{name}.json")), text + "\n")?;
        println!("written: {name}.json");
    }
    Ok(())
}

/// What the funds held are made of, and a world fund as a reference. Market data only: the
/// answers are written as received, into the folder that is never committed.
async fn compositions(
    db: &Db,
    session: &Arc<TrSession>,
    errors: &ErrorLog,
) -> Result<(), Box<dyn Error>> {
    let mut isins = db
        .call(|conn| {
            let mut funds = Vec::new();
            for row in repo::held(conn, &repo::Whose::of("tr"))? {
                let kind = repo::instrument_get(conn, &row.isin)?.map(|found| found.kind);
                if kind.as_deref() == Some("ETF") {
                    push_unique(&mut funds, &row.isin);
                }
            }
            Ok(funds)
        })
        .await?;
    push_unique(&mut isins, FALLBACK_ETF);
    let channel = Channel::open(Kind::Main, Arc::clone(session), errors.clone());
    let mut samples = Samples::new();
    for isin in &isins {
        println!("fund {isin}");
        for topic in ["etfDetails", "etfComposition"] {
            ask(
                &mut samples,
                &format!("{topic}-{isin}"),
                channel.request(json!({ "type": topic, "id": isin })),
            )
            .await;
        }
    }
    channel.close();
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-releves");
    std::fs::create_dir_all(&directory)?;
    for (name, value) in samples {
        let text = serde_json::to_string_pretty(&value)?;
        std::fs::write(
            directory.join(format!("{name}.json")),
            text + "
",
        )?;
        println!("written: {name}.json");
    }
    Ok(())
}

async fn connect(session: &Arc<TrSession>) -> Result<(), Box<dyn Error>> {
    let attempt = session
        .prepare_resume()
        .ok_or("nothing saved: log in with the application first")?;
    let mut status = session.subscribe_status();
    let watched = Arc::clone(session);
    let prompts = tokio::spawn(async move {
        while status.changed().await.is_ok() {
            let state = status.borrow_and_update().state;
            match state {
                ConnectionState::WaitingConfirmation => {
                    println!("Confirm the login in the Trade Republic app on your phone.");
                }
                ConnectionState::NeedsAuthenticatorCode => {
                    println!("Type the code of your authenticator app:");
                    let line = tokio::task::spawn_blocking(|| {
                        let mut line = String::new();
                        std::io::stdin().read_line(&mut line).map(|_| line)
                    })
                    .await;
                    if let Ok(Ok(line)) = line {
                        if let Err(code) = watched.submit_code(line.trim()).await {
                            println!("code refused: {code}");
                        }
                    }
                }
                _ => {}
            }
        }
    });
    session.resume(attempt).await;
    prompts.abort();
    if session.is_authenticated() {
        Ok(())
    } else {
        Err("login failed, see the app_errors table".into())
    }
}

fn text_error(result: Result<Value, AppError>) -> Result<Value, String> {
    result.map_err(|error| error.to_string())
}

/// Stores an answer, or the failure in its place.
fn keep(samples: &mut Samples, name: &str, answer: Result<Value, String>) -> Value {
    match answer {
        Ok(value) => {
            samples.insert(name.to_owned(), value.clone());
            value
        }
        Err(message) => {
            println!("FAILED: {name}");
            samples.insert(name.to_owned(), json!({ "error": message }));
            Value::Null
        }
    }
}

fn normalized(key: &str) -> String {
    key.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Calls `visit` for every key and value of a JSON tree.
fn walk(value: &Value, visit: &mut impl FnMut(&str, &Value)) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                visit(&normalized(key), child);
                walk(child, visit);
            }
        }
        Value::Array(items) => items.iter().for_each(|child| walk(child, visit)),
        _ => {}
    }
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !value.is_empty() && !list.iter().any(|known| known == value) {
        list.push(value.to_owned());
    }
}

#[derive(Default)]
struct Accounts {
    securities: Vec<String>,
    others: Vec<String>,
}

impl Accounts {
    fn add(&mut self, key: &str, value: &str) {
        if key.contains("secaccno") || key.contains("securitiesaccountnumber") {
            push_unique(&mut self.securities, value);
        } else if key.contains("accountnumber") {
            push_unique(&mut self.others, value);
        }
    }
}

fn account_numbers(values: &[&Value]) -> Accounts {
    let mut accounts = Accounts::default();
    for value in values {
        walk(value, &mut |key, child| {
            if let Some(text) = child.as_str() {
                accounts.add(key, text);
            }
        });
    }
    accounts
}

/// Guess used only to choose which instruments to sample.
fn is_pea_account(value: &Value, number: &str) -> bool {
    match value {
        Value::Object(map) => {
            let own = map.values().any(|child| child.as_str() == Some(number));
            let text = Value::Object(map.clone()).to_string().to_lowercase();
            (own && (text.contains("pea") || text.contains("tax_wrapper")))
                || map.values().any(|child| is_pea_account(child, number))
        }
        Value::Array(items) => items.iter().any(|child| is_pea_account(child, number)),
        _ => false,
    }
}

fn is_isin(text: &str) -> bool {
    text.len() == 12
        && text.chars().all(|c| c.is_ascii_alphanumeric())
        && text.chars().take(2).all(|c| c.is_ascii_uppercase())
}

fn isins_in(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    walk(value, &mut |key, child| {
        if let Some(text) = child.as_str() {
            if (key == "isin" || key == "instrumentid") && is_isin(text) {
                push_unique(&mut found, text);
            }
        }
    });
    found
}

/// Held instruments of a country, those of the preferred kind of account first.
fn candidates(held: &[(String, bool)], prefix: &str, prefer_pea: bool) -> Vec<String> {
    let mut matching: Vec<&(String, bool)> = held
        .iter()
        .filter(|(isin, _)| isin.starts_with(prefix))
        .collect();
    matching.sort_by_key(|(_, pea)| *pea != prefer_pea);
    matching.into_iter().map(|(isin, _)| isin.clone()).collect()
}

async fn pick(channel: &Channel, isins: &[String], type_id: &str) -> Option<String> {
    for isin in isins {
        match topics::instrument(channel, isin).await {
            Ok(answer) if answer["typeId"] == type_id => return Some(isin.clone()),
            _ => {}
        }
    }
    None
}

fn exchange_of(instrument: &Value) -> String {
    instrument["exchangeIds"][0]
        .as_str()
        .unwrap_or("LSX")
        .to_owned()
}

/// Saves the first page and the detail of one buy; prints the operation types seen.
async fn timeline(channel: &Channel, samples: &mut Samples) {
    let mut after: Option<String> = None;
    let mut buy: Option<String> = None;
    let mut types = BTreeSet::new();
    for page in 0..TIMELINE_PAGES {
        let answer = text_error(topics::timeline_transactions(channel, after.as_deref()).await);
        let value = if page == 0 {
            keep(samples, "timelineTransactions", answer)
        } else {
            answer.unwrap_or(Value::Null)
        };
        for item in value["items"].as_array().into_iter().flatten() {
            let kind = item["eventType"].as_str().unwrap_or("(none)");
            let amount = item["amount"]["value"].as_f64().unwrap_or(0.0);
            let sign = if amount < 0.0 { "out" } else { "in or zero" };
            types.insert(format!("{kind} [{sign}]"));
            if buy.is_none() && amount < 0.0 && BUY_EVENTS.contains(&kind) {
                buy = item["id"].as_str().map(str::to_owned);
            }
        }
        after = value["cursors"]["after"].as_str().map(str::to_owned);
        if after.is_none() {
            break;
        }
    }
    println!("timeline operation types: {types:?}");
    match buy {
        Some(id) => {
            keep(
                samples,
                "timelineDetailV2",
                text_error(topics::timeline_detail_v2(channel, &id).await),
            );
        }
        None => println!("FAILED: no buy found in the timeline"),
    }
}

/// Tries each undocumented body in turn. Returns the CSV of the first that works.
async fn export(
    session: &TrSession,
    db: &Db,
    samples: &mut Samples,
) -> Result<Option<String>, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    let start = today.checked_sub_days(Days::new(90)).unwrap_or(today);
    let (start, end) = (start.to_string(), today.to_string());
    let since = Utc::now().timestamp();
    let mut failures = Vec::new();
    for body in [
        json!({ "from": start, "to": end }),
        json!({ "startDate": start, "endDate": end }),
    ] {
        match run_export(session, &body).await {
            Ok((response, status, csv)) => {
                samples.insert(
                    "export-request".into(),
                    json!({ "body": body, "response": response, "status": status }),
                );
                return Ok(Some(csv));
            }
            Err(message) => failures.push(json!({ "body": body, "error": message })),
        }
    }
    println!("FAILED: export");
    let answers: Vec<String> = db
        .call(|conn| repo::app_errors_recent(conn, 20))
        .await?
        .into_iter()
        .filter(|row| row.topic == "export" && row.ts >= since)
        .map(|row| row.message)
        .collect();
    samples.insert(
        "export-request".into(),
        json!({ "failed": failures, "answers": answers }),
    );
    Ok(None)
}

async fn run_export(session: &TrSession, body: &Value) -> Result<(Value, Value, String), String> {
    let response = topics::export_request(session, body)
        .await
        .map_err(|e| e.code())?;
    let job = response["jobId"]
        .as_str()
        .ok_or_else(|| format!("no jobId in {response}"))?
        .to_owned();
    let mut last = Value::Null;
    for _ in 0..EXPORT_CHECKS {
        sleep(Duration::from_secs(2)).await;
        last = topics::export_status(session, &job)
            .await
            .map_err(|e| e.code())?;
        match last["status"].as_str() {
            Some("COMPLETED") => {
                let csv = topics::export_download(session, &job)
                    .await
                    .map_err(|e| e.code())?;
                return Ok((response, last, csv));
            }
            Some("FAILED" | "ERROR") => break,
            _ => {}
        }
    }
    Err(format!("export not completed, last status: {last}"))
}

struct CsvTable {
    delimiter: u8,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn read_csv(text: &str) -> Result<CsvTable, csv::Error> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let delimiter = if first.matches(';').count() > first.matches(',').count() {
        b';'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = reader.headers()?.iter().map(str::to_owned).collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        rows.push(record?.iter().map(str::to_owned).collect());
    }
    Ok(CsvTable {
        delimiter,
        headers,
        rows,
    })
}

fn is_personal(key: &str, describes_holder: bool) -> bool {
    let contains = |words: &[&str]| words.iter().any(|word| key.contains(word));
    contains(&PERSONAL_WORDS)
        || contains(&SECRET_WORDS)
        || (describes_holder
            && key != "productname"
            && (key == "tin" || contains(&ACCOUNT_SAMPLE_WORDS)))
}

fn is_signed_link(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("http") && SIGNED_LINK_MARKS.iter().any(|mark| text.contains(mark))
}

fn mask_texts(value: &mut Value) {
    match value {
        Value::String(text) => *text = MASK.into(),
        Value::Object(map) => map.values_mut().for_each(mask_texts),
        Value::Array(items) => items.iter_mut().for_each(mask_texts),
        _ => {}
    }
}

fn involves_other_party(operation_type: &str) -> bool {
    let operation_type = operation_type.to_lowercase();
    OTHER_PARTY_WORDS
        .iter()
        .any(|word| operation_type.contains(word))
}

/// Removes personal data. Instrument names, amounts, fees and taxes stay untouched.
struct Anonymizer {
    /// `ACC1` replaces the first one, and so on.
    accounts: Vec<String>,
    /// Personal values, also removed where they appear inside another text.
    personal: Vec<String>,
}

impl Anonymizer {
    fn new(
        samples: &Samples,
        csv: Option<&str>,
        mut accounts: Accounts,
        mut personal: Vec<String>,
    ) -> Result<Self, csv::Error> {
        for (name, value) in samples {
            let describes_holder = ACCOUNT_SAMPLES.contains(&name.as_str());
            walk(value, &mut |key, child| {
                if let Some(text) = child.as_str() {
                    accounts.add(key, text);
                }
                // Countries and flags are too common to be removed everywhere.
                if is_personal(key, false) && !key.contains("address") && !key.contains("birth")
                    || describes_holder && key.contains("name") && key != "productname"
                {
                    collect_words(child, &mut personal);
                }
            });
        }
        if let Some(csv) = csv {
            let table = read_csv(csv)?;
            for row in &table.rows {
                for (header, field) in table.headers.iter().zip(row) {
                    let key = normalized(header);
                    accounts.add(&key, field);
                    if is_personal(&key, false) {
                        collect_words(&Value::String(field.clone()), &mut personal);
                    }
                }
            }
        }
        let mut all = accounts.securities;
        all.extend(accounts.others);
        // Longest first, so that a name is removed before its parts.
        personal.sort_by_key(|word| std::cmp::Reverse(word.len()));
        Ok(Self {
            accounts: all,
            personal,
        })
    }

    fn text(&self, text: &str) -> String {
        if is_signed_link(text) {
            return MASK.to_owned();
        }
        let mut result = text.to_owned();
        for (index, number) in self.accounts.iter().enumerate() {
            result = result.replace(number, &format!("ACC{}", index + 1));
        }
        for word in &self.personal {
            result = replace_word(&result, word);
        }
        mask_emails(&mask_ibans(&result))
    }

    fn json(&self, value: &mut Value, describes_holder: bool) {
        self.node(value, describes_holder, false);
    }

    /// `other_party` is set inside an operation that names a person or a shop.
    fn node(&self, value: &mut Value, describes_holder: bool, other_party: bool) {
        match value {
            Value::Object(map) => self.object(map, describes_holder, other_party),
            Value::Array(items) => items
                .iter_mut()
                .for_each(|child| self.node(child, describes_holder, other_party)),
            Value::String(text) => *text = self.text(text),
            _ => {}
        }
    }

    fn object(&self, map: &mut Map<String, Value>, describes_holder: bool, inherited: bool) {
        let other_party = inherited
            || map
                .get("eventType")
                .and_then(Value::as_str)
                .is_some_and(involves_other_party);
        for (key, child) in map.iter_mut() {
            let key = normalized(key);
            let label = child.is_string() && (key == "title" || key == "subtitle");
            let hidden = is_personal(&key, describes_holder) || (other_party && label);
            if hidden && !child.is_null() && !child.is_boolean() {
                *child = Value::String(MASK.into());
            } else if key == "cursors" {
                // Page cursors are encoded data that cannot be checked.
                mask_texts(child);
            } else {
                // The trailing block of a list line holds the amount, which is kept.
                self.node(child, describes_holder, other_party && key != "trailing");
            }
        }
    }

    /// Keeps the first lines only.
    fn csv(&self, text: &str) -> Result<Vec<u8>, Box<dyn Error>> {
        let table = read_csv(text)?;
        let keys: Vec<String> = table.headers.iter().map(|h| normalized(h)).collect();
        let mut writer = csv::WriterBuilder::new()
            .delimiter(table.delimiter)
            .flexible(true)
            .from_writer(Vec::new());
        writer.write_record(&table.headers)?;
        for row in table.rows.iter().take(CSV_LINES_KEPT - 1) {
            let other_party = keys
                .iter()
                .zip(row)
                .any(|(key, field)| key.contains("type") && involves_other_party(field));
            let has_counterparty = keys
                .iter()
                .zip(row)
                .any(|(key, field)| key.contains("counterparty") && !field.is_empty());
            let masked = row.iter().enumerate().map(|(index, field)| {
                let key = keys.get(index).map(String::as_str).unwrap_or("");
                let label = key.contains("name") || key.contains("description");
                let hidden = is_personal(key, false)
                    || key == "paymentreference"
                    || ((other_party || has_counterparty) && label);
                if !field.is_empty() && hidden {
                    MASK.to_owned()
                } else {
                    self.text(field)
                }
            });
            writer.write_record(masked)?;
        }
        print_csv_types(&table, &keys);
        Ok(writer.into_inner()?)
    }
}

/// Lists the operation types of the whole export, not only of the lines kept.
fn print_csv_types(table: &CsvTable, keys: &[String]) {
    println!("export columns: {:?}", table.headers);
    println!("export lines: {}", table.rows.len());
    for (index, key) in keys.iter().enumerate() {
        if ["type", "category", "class"]
            .iter()
            .any(|word| key.contains(word))
        {
            let values: BTreeSet<&str> = table
                .rows
                .iter()
                .filter_map(|row| row.get(index).map(String::as_str))
                .collect();
            println!("values of {}: {values:?}", table.headers[index]);
        }
    }
    print_csv_shapes(table, keys);
}

/// For each type, which lines carry shares and the sign of each figure. No value is shown.
fn print_csv_shapes(table: &CsvTable, keys: &[String]) {
    let field = |row: &[String], name: &str| -> String {
        keys.iter()
            .position(|key| key == name)
            .and_then(|index| row.get(index).cloned())
            .unwrap_or_default()
    };
    let sign = |text: String| match text.chars().next() {
        None => "none",
        Some('-') => "negative",
        Some(_) => "positive",
    };
    let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
    for row in &table.rows {
        let shape = format!(
            "{} account={} category={} asset={} shares={} amount={} fee={} tax={}",
            field(row, "type"),
            field(row, "accounttype"),
            field(row, "category"),
            field(row, "assetclass"),
            sign(field(row, "shares")),
            sign(field(row, "amount")),
            sign(field(row, "fee")),
            sign(field(row, "tax")),
        );
        *shapes.entry(shape).or_default() += 1;
    }
    for (shape, count) in shapes {
        println!("{count:4} x {shape}");
    }
}

fn collect_words(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::String(text) if text.chars().count() >= 3 && text != MASK => {
            push_unique(into, text);
        }
        Value::Object(map) => map.values().for_each(|child| collect_words(child, into)),
        Value::Array(items) => items.iter().for_each(|child| collect_words(child, into)),
        _ => {}
    }
}

/// Replaces whole words, ignoring case.
fn replace_word(text: &str, word: &str) -> String {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let characters: Vec<char> = text.chars().collect();
    let needle: Vec<char> = word.chars().map(lower).collect();
    let boundary = |index: usize| characters.get(index).is_none_or(|c| !c.is_alphanumeric());
    let mut result = String::new();
    let mut index = 0;
    while index < characters.len() {
        let end = index + needle.len();
        let found = !needle.is_empty()
            && end <= characters.len()
            && characters[index..end]
                .iter()
                .map(|c| lower(*c))
                .eq(needle.iter().copied())
            && (index == 0 || boundary(index - 1))
            && boundary(end);
        if found {
            result.push_str(MASK);
            index = end;
        } else {
            result.push(characters[index]);
            index += 1;
        }
    }
    result
}

/// Length of the IBAN starting at `start`, written with or without spaces.
fn iban_length(characters: &[char], start: usize) -> Option<usize> {
    let head = characters.get(start..start + 4)?;
    if !(head[..2].iter().all(char::is_ascii_uppercase)
        && head[2..].iter().all(char::is_ascii_digit))
    {
        return None;
    }
    let group = |from: usize| {
        characters[from..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count()
    };
    let first = group(start);
    let mut end = start + first;
    let mut count = first;
    if first == 4 {
        while characters.get(end) == Some(&' ') {
            let next = group(end + 1);
            let digits = characters[end + 1..end + 1 + next]
                .iter()
                .any(char::is_ascii_digit);
            if next == 0 || next > 4 || !digits {
                break;
            }
            end += 1 + next;
            count += next;
        }
    }
    (15..=34).contains(&count).then_some(end - start)
}

fn mask_ibans(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    while index < characters.len() {
        let starts_word = index == 0 || !characters[index - 1].is_ascii_alphanumeric();
        match iban_length(&characters, index).filter(|_| starts_word) {
            Some(length) => {
                result.push_str(MASK);
                index += length;
            }
            None => {
                result.push(characters[index]);
                index += 1;
            }
        }
    }
    result
}

fn mask_emails(text: &str) -> String {
    text.split_inclusive(char::is_whitespace)
        .map(|piece| {
            let word = piece.trim_end();
            let is_email = word
                .split_once('@')
                .is_some_and(|(name, domain)| !name.is_empty() && domain.contains('.'));
            if is_email {
                format!("{MASK}{}", &piece[word.len()..])
            } else {
                piece.to_owned()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anonymizer(samples: &Samples, csv: Option<&str>) -> Anonymizer {
        let values: Vec<&Value> = samples.values().collect();
        Anonymizer::new(samples, csv, account_numbers(&values), vec![]).unwrap()
    }

    #[test]
    fn removes_personal_values_and_numbers_the_accounts() {
        let mut samples = Samples::new();
        samples.insert(
            "account".into(),
            json!({
                "securitiesAccountNumber": "0123456789",
                "cashAccountNumber": "9876543210",
                "name": { "first": "Camille", "last": "Durand" },
                "phoneNumber": "+33600000000",
                "postalAddress": { "city": "Lyon" }
            }),
        );
        samples.insert(
            "timelineTransactions".into(),
            json!({ "items": [
                { "eventType": "BANK_TRANSACTION_INCOMING", "title": "Alex Martin",
                  "subtitle": "De camille durand", "account": "0123456789",
                  "presentation": {
                      "content": { "title": "Alex Martin" },
                      "trailing": { "title": "10,00 €" }
                  } },
                { "eventType": "ORDER_EXECUTED", "title": "Air Liquide",
                  "amount": { "value": -171.46 } }
            ]}),
        );
        let anonymizer = anonymizer(&samples, None);
        for (name, value) in samples.iter_mut() {
            anonymizer.json(value, name == "account");
        }
        let text = serde_json::to_string(&samples).unwrap();
        for hidden in [
            "0123456789",
            "9876543210",
            "Camille",
            "camille",
            "Durand",
            "Alex",
            "+336",
            "Lyon",
        ] {
            assert!(!text.contains(hidden), "{hidden} is still there: {text}");
        }
        assert_eq!(samples["account"]["securitiesAccountNumber"], "ACC1");
        assert_eq!(samples["account"]["cashAccountNumber"], "ACC2");
        let items = &samples["timelineTransactions"]["items"];
        assert_eq!(items[0]["account"], "ACC1");
        assert_eq!(items[0]["presentation"]["trailing"]["title"], "10,00 €");
        assert_eq!(items[1]["title"], "Air Liquide");
        assert_eq!(items[1]["amount"]["value"], -171.46);
    }

    #[test]
    fn masks_ibans_and_emails_inside_texts_but_not_isins() {
        assert_eq!(
            mask_ibans("De FR7630006000011234567890189 pour"),
            "De XXX pour"
        );
        assert_eq!(
            mask_ibans("IBAN FR76 3000 6000 0112 3456 7890 189 reçu"),
            "IBAN XXX reçu"
        );
        for isin in ["FR0000120271", "XF000BTC0017", "logos/US0378331005/v2"] {
            assert_eq!(mask_ibans(isin), isin);
        }
        assert_eq!(mask_emails("à a.b@example.com ici"), "à XXX ici");
    }

    #[test]
    fn removes_signed_links_and_cursors() {
        let mut samples = Samples::new();
        samples.insert(
            "timelineDetailV2".into(),
            json!({
                "payload": "https://files.example/a.pdf?X-Amz-Security-Token=abc&X-Amz-Signature=def",
                "logo": "https://files.example/logo.svg",
                "kid": "https://docs.example/kid.pdf?apiKey=abc",
                "cursors": { "after": "abc123", "before": null }
            }),
        );
        let anonymizer = anonymizer(&samples, None);
        let value = samples.get_mut("timelineDetailV2").unwrap();
        anonymizer.json(value, false);
        assert_eq!(value["payload"], MASK);
        assert_eq!(value["logo"], "https://files.example/logo.svg");
        assert_eq!(value["kid"], MASK);
        assert_eq!(value["cursors"]["after"], MASK);
        assert!(value["cursors"]["before"].is_null());
    }

    #[test]
    fn masks_csv_columns_and_keeps_30_lines() {
        let mut csv = String::from("date;type;name;amount;counterparty_iban\n");
        csv.push_str("2026-11-01;TRANSFER_INBOUND;Alex Martin;10;FR761234\n");
        for _ in 0..40 {
            csv.push_str("2026-11-02;BUY;Air Liquide;-171,46;\n");
        }
        let samples = Samples::new();
        let result = anonymizer(&samples, Some(&csv)).csv(&csv).unwrap();
        let text = String::from_utf8(result).unwrap();
        assert_eq!(text.lines().count(), 30);
        assert!(text.contains("TRANSFER_INBOUND;XXX;10;XXX"));
        assert!(text.contains("BUY;Air Liquide;-171,46;"));
    }
}
