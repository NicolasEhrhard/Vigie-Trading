//! Official CSV export of the operations, turned into normalised operations (§ 6.1).

use std::collections::BTreeSet;
use std::time::Duration;

use chrono::{DateTime, NaiveDate};
use serde_json::{json, Map, Value};
use tokio::time::sleep;

use crate::domain::classify::{classify, Kind, FREE_RECEIPT};
use crate::error::AppError;
use crate::tr::auth::TrSession;
use crate::tr::models::{self, ExportJob};
use crate::tr::topics;

const TOPIC: &str = "export";
const STATUS_INTERVAL: Duration = Duration::from_secs(2);
const STATUS_CHECKS: usize = 150;
const CRYPTO_ACCOUNT: &str = "CRYPTO";

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub id: String,
    pub account_id: String,
    /// Unix seconds UTC.
    pub ts: i64,
    pub kind: Kind,
    pub tr_type: String,
    pub isin: Option<String>,
    /// Ticker symbol, used to find the ISIN of a crypto when the line does not give it.
    pub symbol: Option<String>,
    pub shares: Option<f64>,
    pub price: Option<f64>,
    pub amount: f64,
    pub fee: f64,
    pub tax: f64,
    /// Original line, as JSON.
    pub raw: String,
}

/// Identifiers of the securities accounts.
#[derive(Debug, Default, Clone)]
pub struct AccountIds {
    pub pea: Option<String>,
    pub cto: Option<String>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub operations: Vec<Operation>,
    pub unknown_types: BTreeSet<String>,
    /// Lines that could not be read, with the reason.
    pub problems: Vec<String>,
}

/// Asks for the export between two days and waits for the file.
pub async fn download(
    session: &TrSession,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<String, AppError> {
    // The web calls have already recorded their failures.
    let failed = |message: String| AppError::Tr {
        topic: TOPIC.into(),
        message,
    };
    let body = json!({ "from": from.to_string(), "to": to.to_string() });
    let answer = topics::export_request(session, &body)
        .await
        .map_err(|error| failed(error.code()))?;
    let job: ExportJob = models::read(answer)?;
    for _ in 0..STATUS_CHECKS {
        sleep(STATUS_INTERVAL).await;
        let answer = topics::export_status(session, &job.job_id)
            .await
            .map_err(|error| failed(error.code()))?;
        let status: ExportJob = models::read(answer)?;
        match status.status.as_str() {
            "COMPLETED" => {
                return topics::export_download(session, &job.job_id)
                    .await
                    .map_err(|error| failed(error.code()));
            }
            "PENDING" | "RUNNING" | "PROCESSING" => {}
            other => return Err(AppError::Invalid(format!("Export en échec : {other}"))),
        }
    }
    Err(AppError::Invalid("Export non terminé à temps".into()))
}

pub fn parse_csv(text: &str, accounts: &AccountIds) -> Result<Parsed, AppError> {
    let unreadable = AppError::Invalid;
    let mut reader = csv::Reader::from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| unreadable(format!("Fichier illisible : {error}")))?
        .clone();
    for column in [
        "datetime",
        "account_type",
        "type",
        "asset_class",
        "symbol",
        "shares",
        "price",
        "amount",
        "fee",
        "tax",
        "currency",
        "description",
        "transaction_id",
    ] {
        if !headers.iter().any(|header| header == column) {
            return Err(unreadable(format!("Champ attendu manquant : {column}")));
        }
    }

    let mut parsed = Parsed::default();
    for (index, record) in reader.records().enumerate() {
        let record = record.map_err(|error| unreadable(format!("Fichier illisible : {error}")))?;
        let row: Map<String, Value> = headers
            .iter()
            .zip(record.iter())
            .map(|(header, field)| (header.to_owned(), Value::String(field.to_owned())))
            .collect();
        match operation(&row, accounts) {
            Ok((operation, known)) => {
                if !known {
                    parsed.unknown_types.insert(operation.tr_type.clone());
                }
                parsed.operations.push(operation);
            }
            // The first line of the file holds the headers.
            Err(reason) => parsed
                .problems
                .push(format!("Ligne {} : {reason}", index + 2)),
        }
    }
    Ok(parsed)
}

fn operation(row: &Map<String, Value>, accounts: &AccountIds) -> Result<(Operation, bool), String> {
    let field = |name: &str| row.get(name).and_then(Value::as_str).unwrap_or("").trim();
    let figure = |name: &str| -> Result<Option<f64>, String> {
        match field(name) {
            "" => Ok(None),
            text => text
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(Some)
                .ok_or_else(|| format!("nombre illisible dans {name}")),
        }
    };

    let id = field("transaction_id");
    if id.is_empty() {
        return Err("Champ attendu manquant : transaction_id".into());
    }
    let ts = DateTime::parse_from_rfc3339(field("datetime"))
        .map_err(|_| "date illisible dans datetime".to_owned())?
        .timestamp();
    let account_id = match (field("account_type"), field("asset_class")) {
        ("PEA", _) => accounts.pea.clone(),
        ("DEFAULT", "CRYPTO") => Some(CRYPTO_ACCOUNT.to_owned()),
        ("DEFAULT", _) => accounts.cto.clone(),
        _ => None,
    }
    .ok_or_else(|| format!("compte inconnu : {}", field("account_type")))?;
    if !matches!(field("currency"), "" | "EUR") {
        return Err(format!("devise inattendue : {}", field("currency")));
    }

    let tr_type = field("type");
    let known = classify(tr_type);
    let kind = known.unwrap_or(Kind::Ignore);
    // A line that does not count, or shares received without a payment, has no amount.
    let gross = match figure("amount")? {
        Some(gross) => gross,
        None if kind == Kind::Ignore || tr_type == FREE_RECEIPT => 0.0,
        None => {
            return Err(format!("Champ attendu manquant : amount (type {tr_type})"));
        }
    };
    let fee = figure("fee")?.unwrap_or(0.0);
    let tax = figure("tax")?.unwrap_or(0.0);
    // Fees and taxes are negative in the file.
    let amount = match kind {
        Kind::Buy => -(gross + fee + tax),
        Kind::Sell => gross + fee + tax,
        Kind::Dividend => gross + tax,
        Kind::Ignore => gross.abs(),
    };
    let shares = figure("shares")?.map(f64::abs);
    if matches!(kind, Kind::Buy | Kind::Sell) && shares.is_none() {
        return Err("Champ attendu manquant : shares".into());
    }

    let symbol = Some(field("symbol")).filter(|symbol| !symbol.is_empty());
    // For a crypto the symbol column is a ticker and the ISIN is in the description.
    let isin = symbol
        .filter(|symbol| is_isin(symbol))
        .or_else(|| {
            symbol?;
            field("description")
                .split_whitespace()
                .find(|word| word.starts_with("XF") && is_isin(word))
        })
        .map(str::to_owned);

    let operation = Operation {
        id: id.to_owned(),
        account_id,
        ts,
        kind,
        tr_type: tr_type.to_owned(),
        isin,
        symbol: symbol.map(str::to_owned),
        shares,
        price: figure("price")?,
        amount,
        fee: fee.abs(),
        tax: tax.abs(),
        raw: Value::Object(row.clone()).to_string(),
    };
    Ok((operation, known.is_some()))
}

fn is_isin(text: &str) -> bool {
    text.len() == 12
        && text.chars().all(|c| c.is_ascii_alphanumeric())
        && text.chars().take(2).all(|c| c.is_ascii_uppercase())
        && text.ends_with(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn sample() -> Parsed {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-samples/export.csv");
        let accounts = AccountIds {
            pea: Some("ACC2".into()),
            cto: Some("ACC1".into()),
        };
        parse_csv(&std::fs::read_to_string(path).unwrap(), &accounts).unwrap()
    }

    fn find<'a>(parsed: &'a Parsed, id_start: &str) -> &'a Operation {
        parsed
            .operations
            .iter()
            .find(|operation| operation.id.starts_with(id_start))
            .unwrap()
    }

    fn close(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    #[test]
    fn reads_every_line_of_the_sample() {
        let parsed = sample();
        assert_eq!(parsed.operations.len(), 29);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        assert!(parsed.unknown_types.is_empty());
    }

    #[test]
    fn amounts_follow_the_validated_rules() {
        let parsed = sample();

        let buy = find(&parsed, "b6b430d6");
        assert_eq!(buy.kind, Kind::Buy);
        assert_eq!(buy.account_id, "ACC1");
        assert_eq!(buy.isin.as_deref(), Some("US88160R1014"));
        assert_eq!(buy.shares, Some(3.0));
        assert!(close(buy.amount, 942.25) && close(buy.fee, 1.0));

        let sell = find(&parsed, "5904c131");
        assert_eq!(sell.kind, Kind::Sell);
        assert_eq!(sell.shares, Some(30.0));
        assert!(close(sell.amount, 1657.40));

        let dividend = find(&parsed, "01a08578");
        assert_eq!(dividend.kind, Kind::Dividend);
        assert!(close(dividend.amount, 6.43) && close(dividend.tax, 3.77));
    }

    #[test]
    fn puts_crypto_and_pea_lines_in_their_accounts() {
        let parsed = sample();
        let crypto = find(&parsed, "cec3ee4d");
        assert_eq!(crypto.account_id, "CRYPTO");
        assert_eq!(crypto.isin.as_deref(), Some("XF000BTC0017"));
        assert_eq!(crypto.symbol.as_deref(), Some("BTC"));

        // A line that does not count may have no amount.
        let transfer = find(&parsed, "01a0620e");
        assert_eq!(transfer.account_id, "ACC2");
        assert_eq!(transfer.kind, Kind::Ignore);
        assert!(transfer.isin.is_none());
    }

    #[test]
    fn reports_unknown_types_and_missing_columns() {
        let header = "datetime,account_type,type,asset_class,symbol,shares,price,amount,fee,tax,currency,description,transaction_id";
        let line = "2026-11-02T10:00:00Z,DEFAULT,NEW_THING,,,,,5,,,EUR,,abc";
        let accounts = AccountIds {
            pea: None,
            cto: Some("1".into()),
        };
        let no_amount =
            "2026-11-03T10:00:00Z,DEFAULT,SHARES_ONLY,STOCK,US88160R1014,2,,,,,EUR,,def";
        let broken = "2026-11-04T10:00:00Z,DEFAULT,BUY,STOCK,US88160R1014,2,,,,,EUR,,ghi";
        let file = format!("{header}\n{line}\n{no_amount}\n{broken}\n");
        let parsed = parse_csv(&file, &accounts).unwrap();
        assert_eq!(parsed.operations.len(), 2);
        assert_eq!(parsed.operations[0].kind, Kind::Ignore);
        assert!(parsed.unknown_types.contains("NEW_THING"));
        assert!(parsed.unknown_types.contains("SHARES_ONLY"));
        assert_eq!(parsed.operations[1].amount, 0.0);
        assert!(parsed.problems[0].contains("type BUY"));
        assert!(parse_csv("date,type\n", &accounts).is_err());
    }
}
