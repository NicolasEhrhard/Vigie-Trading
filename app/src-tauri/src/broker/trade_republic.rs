//! The Trade Republic connector (PLAN-7 lot 84).
//!
//! It wraps what `tr/` knows how to ask (`account_pairs`, `compact_portfolio_by_type`, the
//! official export) and gives back the vocabulary of `broker::model`. Everything that is a
//! Trade Republic word stays here: the product types of the accounts, the types of operation
//! and what each of them means for Vigie (`Kind` and `Flow`), the crypto account.
//!
//! The functions that read the answers (`accounts_from`, `holdings_from`, `parse_csv`) take no
//! connection: the samples of `docs/tr-samples` replay through them without a network.

use chrono::{DateTime, NaiveDate};
use serde_json::{Map, Value};

use super::model::{
    AccountKind, AccountsRead, BrokerAccount, BrokerOperation, BrokerPosition, Holdings,
    InstrumentRef, KnownAccount, Nature, OperationsRead,
};
use super::Family;
use crate::domain::classify::{Flow, Kind};
use crate::error::AppError;
use crate::tr::auth::TrSession;
use crate::tr::export;
use crate::tr::models::{self, AccountPairs, CompactPortfolio};
use crate::tr::topics;
use crate::tr::ws::Channel;

/// Account of the crypto-currencies: Trade Republic lists them with the securities account.
pub const CRYPTO_ACCOUNT: &str = "CRYPTO";

/// Shares brought in without a payment (transfer or contribution). The file gives no
/// amount: they count as bought at the close of the day they arrived.
pub const FREE_RECEIPT: &str = "FREE_RECEIPT";

/// What is asked about one instrument or one search, not about the account: a failure there (an
/// instrument Trade Republic does not list, most often) says nothing of the connection.
pub const INSTRUMENT_TOPICS: [&str; 9] = [
    "aggregateHistoryLight",
    "etfDetails",
    "instrument",
    "instrumentSuitability",
    "neonNews",
    "neonSearch",
    "neonSearchTags",
    "stockDetails",
    "ticker",
];

/// What Vigie does with a type of operation of Trade Republic, as validated in
/// `docs/tr-correspondances.md`. `None` for a type never seen: it counts as `Kind::Ignore`
/// and must be reported.
pub fn classify(broker_type: &str) -> Option<Kind> {
    match broker_type {
        "BUY" | FREE_RECEIPT => Some(Kind::Buy),
        "SELL" => Some(Kind::Sell),
        "DIVIDEND" => Some(Kind::Dividend),
        "INTEREST_PAYMENT"
        | "CARD_TRANSACTION"
        | "GIFT"
        | "REFERRAL"
        | "TRANSFER_IN"
        | "TRANSFER_OUT"
        | "TRANSFER_INBOUND"
        | "TRANSFER_INSTANT_INBOUND" => Some(Kind::Ignore),
        _ => None,
    }
}

/// The `flow` of a Trade Republic type. Two types that the calculations treat differently
/// never share a value: `TRANSFER_IN` counts in the payments of the PEA, `TRANSFER_INBOUND`
/// does not. Must agree with the `UPDATE` of `db/migrate_v9.sql`.
pub fn flow_of(broker_type: &str) -> Flow {
    match broker_type {
        "BUY" | "SELL" | "DIVIDEND" => Flow::None,
        FREE_RECEIPT => Flow::SharesIn,
        "TRANSFER_IN" => Flow::PeaDeposit,
        "TRANSFER_INBOUND" | "TRANSFER_INSTANT_INBOUND" => Flow::Deposit,
        "TRANSFER_OUT" => Flow::Withdrawal,
        "INTEREST_PAYMENT" => Flow::Interest,
        "CARD_TRANSACTION" => Flow::Card,
        "GIFT" | "REFERRAL" => Flow::Bonus,
        _ => Flow::Other,
    }
}

/// The live handle of the connector: the two links `tr/` keeps open while an account is
/// connected.
#[derive(Clone, Copy)]
pub struct TradeRepublic<'a> {
    pub channel: &'a Channel,
    pub session: &'a TrSession,
}

impl TradeRepublic<'_> {
    pub async fn accounts(&self) -> Result<AccountsRead, AppError> {
        let answer = topics::account_pairs(self.channel).await?;
        Ok(accounts_from(models::read(answer)?))
    }

    /// The positions of one account. Crypto-currencies come with the securities account: the
    /// account of the crypto-currencies has nothing of its own to ask.
    pub async fn positions(&self, account: &KnownAccount) -> Result<Holdings, AppError> {
        if account.kind == AccountKind::Crypto {
            return Ok(Holdings::default());
        }
        let answer = topics::compact_portfolio_by_type(self.channel, &account.external_id).await?;
        Ok(holdings_from(account, models::read(answer)?))
    }

    /// The operations between two days, from the official export.
    pub async fn operations(
        &self,
        accounts: &[KnownAccount],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<OperationsRead, AppError> {
        let csv = export::download(self.session, from, to).await?;
        parse_csv(&csv, accounts)
    }
}

/// The accounts of an `accountPairs` answer. A securities account of the `DEFAULT` product is
/// the CTO, and brings the account of the crypto-currencies with it.
pub fn accounts_from(pairs: AccountPairs) -> AccountsRead {
    let account = |external_id: String, kind: AccountKind, label: &str| BrokerAccount {
        external_id,
        kind,
        family: Family::Cash,
        currency: "EUR".into(),
        label: label.into(),
    };
    let mut read = AccountsRead::default();
    for pair in pairs.accounts {
        match pair.product_type.as_str() {
            "TAX_WRAPPER" => {
                read.accounts.push(account(
                    pair.securities_account_number,
                    AccountKind::Pea,
                    "PEA",
                ));
            }
            "DEFAULT" => {
                read.accounts.push(account(
                    pair.securities_account_number,
                    AccountKind::Cto,
                    "CTO",
                ));
                read.accounts.push(account(
                    CRYPTO_ACCOUNT.into(),
                    AccountKind::Crypto,
                    "Crypto",
                ));
            }
            other => read.unknown.push(other.to_owned()),
        }
    }
    read
}

fn nature_of(type_id: &str) -> Nature {
    match models::instrument_kind(type_id) {
        "STOCK" => Nature::Stock,
        "ETF" => Nature::Etf,
        "CRYPTO" => Nature::Crypto,
        _ => Nature::Other,
    }
}

/// The positions of a `compactPortfolioByType` answer. The cryptos of the portfolio of the
/// CTO belong to the account of the crypto-currencies, and a read of the CTO replaces both.
pub fn holdings_from(account: &KnownAccount, portfolio: CompactPortfolio) -> Holdings {
    let mut holdings = Holdings {
        covers: vec![account.external_id.clone()],
        positions: Vec::new(),
    };
    if account.kind == AccountKind::Cto {
        holdings.covers.push(CRYPTO_ACCOUNT.to_owned());
    }
    for category in portfolio.categories {
        let owner = if category.category_type == "cryptos" {
            CRYPTO_ACCOUNT
        } else {
            account.external_id.as_str()
        };
        for position in category.positions {
            holdings.positions.push(BrokerPosition {
                account: owner.to_owned(),
                quantity: position.net_size,
                instrument: InstrumentRef {
                    code: position.isin.clone(),
                    isin: Some(position.isin),
                    name: position.name,
                    nature: nature_of(&position.instrument_type),
                },
            });
        }
    }
    holdings
}

pub fn parse_csv(text: &str, accounts: &[KnownAccount]) -> Result<OperationsRead, AppError> {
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

    let account_of = |kind: AccountKind| {
        accounts
            .iter()
            .find(|account| account.kind == kind)
            .map(|account| account.external_id.clone())
    };
    let (pea, cto) = (account_of(AccountKind::Pea), account_of(AccountKind::Cto));

    let mut read = OperationsRead::default();
    for (index, record) in reader.records().enumerate() {
        let record = record.map_err(|error| unreadable(format!("Fichier illisible : {error}")))?;
        let row: Map<String, Value> = headers
            .iter()
            .zip(record.iter())
            .map(|(header, field)| (header.to_owned(), Value::String(field.to_owned())))
            .collect();
        match operation(&row, pea.as_deref(), cto.as_deref()) {
            Ok((operation, known)) => {
                if !known {
                    read.unknown_types.insert(operation.broker_type.clone());
                }
                read.operations.push(operation);
            }
            // The first line of the file holds the headers.
            Err(reason) => read
                .problems
                .push(format!("Ligne {} : {reason}", index + 2)),
        }
    }
    Ok(read)
}

fn operation(
    row: &Map<String, Value>,
    pea: Option<&str>,
    cto: Option<&str>,
) -> Result<(BrokerOperation, bool), String> {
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
    let account = match (field("account_type"), field("asset_class")) {
        ("PEA", _) => pea.map(str::to_owned),
        ("DEFAULT", "CRYPTO") => Some(CRYPTO_ACCOUNT.to_owned()),
        ("DEFAULT", _) => cto.map(str::to_owned),
        _ => None,
    }
    .ok_or_else(|| format!("compte inconnu : {}", field("account_type")))?;
    if !matches!(field("currency"), "" | "EUR") {
        return Err(format!("devise inattendue : {}", field("currency")));
    }

    let broker_type = field("type");
    let known = classify(broker_type);
    let kind = known.unwrap_or(Kind::Ignore);
    // A line that does not count, or shares received without a payment, has no amount.
    let gross = match figure("amount")? {
        Some(gross) => gross,
        None if kind == Kind::Ignore || broker_type == FREE_RECEIPT => 0.0,
        None => {
            return Err(format!(
                "Champ attendu manquant : amount (type {broker_type})"
            ));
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
    let quantity = figure("shares")?.map(f64::abs);
    if matches!(kind, Kind::Buy | Kind::Sell) && quantity.is_none() {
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
    let nature = if account == CRYPTO_ACCOUNT {
        Nature::Crypto
    } else {
        Nature::Other
    };
    let instrument = symbol.map(|code| InstrumentRef {
        isin,
        code: code.to_owned(),
        name: String::new(),
        nature,
    });

    let operation = BrokerOperation {
        id: id.to_owned(),
        account,
        ts,
        kind,
        flow: flow_of(broker_type),
        broker_type: broker_type.to_owned(),
        instrument,
        quantity,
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

    fn sample_text(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/tr-samples")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    fn known(id: &str, kind: AccountKind) -> KnownAccount {
        KnownAccount {
            external_id: id.into(),
            kind,
        }
    }

    fn sample() -> OperationsRead {
        let accounts = [
            known("ACC2", AccountKind::Pea),
            known("ACC1", AccountKind::Cto),
        ];
        parse_csv(&sample_text("export.csv"), &accounts).unwrap()
    }

    fn find<'a>(read: &'a OperationsRead, id_start: &str) -> &'a BrokerOperation {
        read.operations
            .iter()
            .find(|operation| operation.id.starts_with(id_start))
            .unwrap()
    }

    fn isin_of(operation: &BrokerOperation) -> Option<&str> {
        operation.instrument.as_ref()?.isin.as_deref()
    }

    fn close(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    #[test]
    fn follows_the_validated_table() {
        assert_eq!(classify("BUY"), Some(Kind::Buy));
        assert_eq!(classify("FREE_RECEIPT"), Some(Kind::Buy));
        assert_eq!(classify("SELL"), Some(Kind::Sell));
        assert_eq!(classify("DIVIDEND"), Some(Kind::Dividend));
        assert_eq!(classify("CARD_TRANSACTION"), Some(Kind::Ignore));
        assert_eq!(classify("SOMETHING_NEW"), None);
    }

    #[test]
    fn reads_every_line_of_the_sample() {
        let read = sample();
        assert_eq!(read.operations.len(), 29);
        assert!(read.problems.is_empty(), "{:?}", read.problems);
        assert!(read.unknown_types.is_empty());
    }

    #[test]
    fn amounts_follow_the_validated_rules() {
        let read = sample();

        let buy = find(&read, "b6b430d6");
        assert_eq!(buy.kind, Kind::Buy);
        assert_eq!(buy.account, "ACC1");
        assert_eq!(isin_of(buy), Some("US88160R1014"));
        assert_eq!(buy.quantity, Some(3.0));
        assert!(close(buy.amount, 942.25) && close(buy.fee, 1.0));

        let sell = find(&read, "5904c131");
        assert_eq!(sell.kind, Kind::Sell);
        assert_eq!(sell.quantity, Some(30.0));
        assert!(close(sell.amount, 1657.40));

        let dividend = find(&read, "01a08578");
        assert_eq!(dividend.kind, Kind::Dividend);
        assert!(close(dividend.amount, 6.43) && close(dividend.tax, 3.77));
    }

    #[test]
    fn puts_crypto_and_pea_lines_in_their_accounts() {
        let read = sample();
        let crypto = find(&read, "cec3ee4d");
        assert_eq!(crypto.account, "CRYPTO");
        assert_eq!(isin_of(crypto), Some("XF000BTC0017"));
        let instrument = crypto.instrument.as_ref().unwrap();
        assert_eq!(instrument.code, "BTC");
        assert_eq!(instrument.nature, Nature::Crypto);

        // A line that does not count may have no amount.
        let transfer = find(&read, "01a0620e");
        assert_eq!(transfer.account, "ACC2");
        assert_eq!(transfer.kind, Kind::Ignore);
        assert!(transfer.instrument.is_none());
    }

    #[test]
    fn every_line_of_the_sample_carries_the_flow_of_its_type() {
        for operation in sample().operations {
            assert_eq!(
                operation.flow,
                flow_of(&operation.broker_type),
                "{}",
                operation.broker_type
            );
            // A purchase, a sale or a dividend says everything through its `Kind`.
            let traded = matches!(operation.kind, Kind::Sell | Kind::Dividend)
                || operation.broker_type == "BUY";
            assert_eq!(operation.flow == Flow::None, traded);
        }
    }

    #[test]
    fn reports_unknown_types_and_missing_columns() {
        let header = "datetime,account_type,type,asset_class,symbol,shares,price,amount,fee,tax,currency,description,transaction_id";
        let line = "2026-11-02T10:00:00Z,DEFAULT,NEW_THING,,,,,5,,,EUR,,abc";
        let accounts = [known("1", AccountKind::Cto)];
        let no_amount =
            "2026-11-03T10:00:00Z,DEFAULT,SHARES_ONLY,STOCK,US88160R1014,2,,,,,EUR,,def";
        let broken = "2026-11-04T10:00:00Z,DEFAULT,BUY,STOCK,US88160R1014,2,,,,,EUR,,ghi";
        let file = format!("{header}\n{line}\n{no_amount}\n{broken}\n");
        let read = parse_csv(&file, &accounts).unwrap();
        assert_eq!(read.operations.len(), 2);
        assert_eq!(read.operations[0].kind, Kind::Ignore);
        assert_eq!(read.operations[0].flow, Flow::Other);
        assert!(read.unknown_types.contains("NEW_THING"));
        assert!(read.unknown_types.contains("SHARES_ONLY"));
        assert_eq!(read.operations[1].amount, 0.0);
        assert!(read.problems[0].contains("type BUY"));
        assert!(parse_csv("date,type\n", &accounts).is_err());
    }

    #[test]
    fn finds_the_accounts_of_the_sample() {
        let pairs: AccountPairs = serde_json::from_str(&sample_text("accountPairs.json")).unwrap();
        let read = accounts_from(pairs);
        assert!(read.unknown.is_empty());
        let found: Vec<_> = read
            .accounts
            .iter()
            .map(|a| (a.external_id.as_str(), a.kind, a.label.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("ACC1", AccountKind::Cto, "CTO"),
                ("CRYPTO", AccountKind::Crypto, "Crypto"),
                ("ACC2", AccountKind::Pea, "PEA"),
            ]
        );
        assert!(read
            .accounts
            .iter()
            .all(|a| a.family == Family::Cash && a.currency == "EUR"));
    }

    #[test]
    fn an_account_type_never_seen_is_reported_not_created() {
        let pairs: AccountPairs = serde_json::from_str(
            r#"{"accounts":[{"securitiesAccountNumber":"Z1","productType":"MARGIN"}]}"#,
        )
        .unwrap();
        let read = accounts_from(pairs);
        assert!(read.accounts.is_empty());
        assert_eq!(read.unknown, ["MARGIN"]);
    }

    #[test]
    fn a_read_of_the_cto_replaces_the_crypto_account_too() {
        let portfolio =
            |file: &str| -> CompactPortfolio { serde_json::from_str(&sample_text(file)).unwrap() };
        let cto = holdings_from(
            &known("ACC1", AccountKind::Cto),
            portfolio("compactPortfolioByType-ACC1.json"),
        );
        assert_eq!(cto.covers, ["ACC1", "CRYPTO"]);
        assert!(!cto.positions.is_empty());
        for position in &cto.positions {
            let crypto = position.instrument.nature == Nature::Crypto;
            assert_eq!(position.account == CRYPTO_ACCOUNT, crypto);
            assert_eq!(
                position.instrument.isin.as_deref(),
                Some(&*position.instrument.code)
            );
        }

        let pea = holdings_from(
            &known("ACC2", AccountKind::Pea),
            portfolio("compactPortfolioByType-ACC2.json"),
        );
        assert_eq!(pea.covers, ["ACC2"]);
        assert!(pea.positions.iter().all(|p| p.account == "ACC2"));
    }

    /// The rows that the code wrote from `export.csv` before there was a connector
    /// (`tests/photographie/export-csv-attendu.txt`, recorded at the end of lot 83): replaying
    /// the sample through the connector writes the same rows, byte for byte.
    #[test]
    fn the_sample_writes_the_rows_it_wrote_before_the_connector() {
        use crate::db::{repo, Db};
        let accounts = [
            known("ACC2", AccountKind::Pea),
            known("ACC1", AccountKind::Cto),
        ];
        let read = parse_csv(&sample_text("export.csv"), &accounts).unwrap();

        let file = std::env::temp_dir().join(format!("vigie-connecteur-{}.db", std::process::id()));
        drop(Db::open(&file).unwrap());
        let mut conn = rusqlite::Connection::open(&file).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts(id, kind, label) VALUES
             ('ACC1', 'CTO', 'CTO'), ('ACC2', 'PEA', 'PEA'), ('CRYPTO', 'CRYPTO', 'Crypto')",
        )
        .unwrap();
        repo::transactions_upsert(&mut conn, &read.operations).unwrap();
        let mut statement = conn
            .prepare(
                "SELECT id, account_id, ts, kind, broker_type, flow, isin, shares, price,
                        amount, fee, tax, raw FROM transactions ORDER BY id",
            )
            .unwrap();
        let rows: Vec<String> = statement
            .query_map([], |row| {
                let mut cells = Vec::new();
                for index in 0..13 {
                    let value: rusqlite::types::Value = row.get(index)?;
                    cells.push(format!("{value:?}"));
                }
                Ok(cells.join("|"))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut text = rows.join("\n");
        text.push_str(&format!(
            "\nunknown={:?}\nproblems={:?}\n",
            read.unknown_types, read.problems
        ));
        drop(statement);
        drop(conn);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
        }
        let expected = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/photographie/export-csv-attendu.txt"),
        )
        .unwrap();
        assert_eq!(text.replace("\r\n", "\n"), expected.replace("\r\n", "\n"));
    }

    #[test]
    fn a_crypto_is_found_again_by_its_symbol_through_the_aliases() {
        use crate::broker::catalogue::TRADE_REPUBLIC;
        use crate::db::{repo, Db};
        let file = std::env::temp_dir().join(format!("vigie-alias-{}.db", std::process::id()));
        drop(Db::open(&file).unwrap());
        let conn = rusqlite::Connection::open(&file).unwrap();
        let row = |isin: &str, kind: &str, symbol: Option<&str>| repo::InstrumentRow {
            isin: isin.into(),
            name: "x".into(),
            kind: kind.into(),
            tr_exchange: None,
            tr_symbol: symbol.map(str::to_owned),
            pea_eligible: None,
            updated_at: 1,
        };
        repo::instrument_save(&conn, &row("XF000BTC0017", "CRYPTO", Some("BTC"))).unwrap();
        // A stock has a symbol too, but it is not named by it in the export.
        repo::instrument_save(&conn, &row("US0000000002", "STOCK", Some("AAA"))).unwrap();
        repo::instrument_save(&conn, &row("XF000ETH0014", "CRYPTO", None)).unwrap();
        let find = |code: &str| repo::isin_by_alias(&conn, TRADE_REPUBLIC, code).unwrap();
        assert_eq!(find("BTC").as_deref(), Some("XF000BTC0017"));
        assert_eq!(find("AAA"), None);
        assert_eq!(find("ETH"), None);
        // Another broker's codes are its own.
        assert_eq!(repo::isin_by_alias(&conn, "AUTRE", "BTC").unwrap(), None);
        drop(conn);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
        }
    }
}
