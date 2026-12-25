//! What the export says, translated into the vocabulary of the calculations. The rules and the
//! traps are in `docs/xtb.md`.

use std::collections::BTreeSet;

use crate::broker::model::{
    BrokerOperation, BrokerPosition, InstrumentRef, Nature, OperationsRead,
};
use crate::domain::classify::{Flow, Kind};
use crate::error::AppError;

use crate::workbook::{invalid, sheets, Line, Sheet};

const CASH: &str = "Cash Operations";
const OPEN: &str = "Open Positions";
const CFD: &str = "CFD";
/// Rounding of the sum of amounts in cents.
const CENT: f64 = 0.005;
/// 1 January 1970, in days of Excel.
const EPOCH: f64 = 25_569.0;

/// One export, for one account.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The number of the account at XTB.
    pub account: String,
    /// `None` when the file does not tell it.
    pub currency: Option<String>,
    /// The period asked for, which may start long before the account (seconds UTC).
    pub from: i64,
    pub to: i64,
    /// `unknown_types` are kept and to be reported; `problems` too.
    pub operations: OperationsRead,
    pub positions: Vec<BrokerPosition>,
    /// When the positions were read. They are those of the day of the export, whatever the
    /// period: they only check the operations when `to` reaches that day.
    pub positions_at: i64,
    pub set_aside: SetAside,
}

/// The lines of CFD, which Vigie does not count (PLAN-11 D3).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SetAside {
    pub lines: usize,
    /// What they brought or cost, in euros.
    pub result: f64,
}

/// Reads an export, or refuses it whole with a sentence for the user.
pub fn read(bytes: &[u8]) -> Result<Statement, AppError> {
    let sheets = sheets("XTB", bytes, &[CASH, OPEN])?;
    let (cash, open) = (&sheets[0], &sheets[1]);
    let account = account_of(cash)?;
    if account_of(open)? != account {
        return Err(invalid(
            "Les feuilles de ce fichier ne parlent pas du même compte.",
        ));
    }
    let currency = currency_of(open)?;
    let (operations, set_aside) = operations_of(cash, &account)?;
    Ok(Statement {
        from: moment(cash, "Date from (UTC)")?,
        to: moment(cash, "Date to (UTC)")?,
        positions: positions_of(open, &account)?,
        positions_at: moment(open, "Data as of report generated")?,
        account,
        currency,
        operations,
        set_aside,
    })
}

fn account_of(sheet: &Sheet) -> Result<String, AppError> {
    sheet
        .labelled("Account number")
        .map(|value| value.text())
        .filter(|text| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or_else(|| invalid("Le numéro de compte est absent de ce fichier."))
}

/// Seconds UTC of a day number of Excel.
fn seconds(days: f64) -> Option<i64> {
    // From 1970 to 2199: anything else is not a date of an export.
    (EPOCH..109_575.0)
        .contains(&days)
        .then(|| ((days - EPOCH) * 86_400.0).round() as i64)
}

fn moment(sheet: &Sheet, label: &str) -> Result<i64, AppError> {
    sheet
        .labelled(label)
        .and_then(|value| seconds(value.number()?))
        .ok_or_else(|| invalid(format!("La date « {label} » est absente ou illisible.")))
}

fn currency_of(open: &Sheet) -> Result<Option<String>, AppError> {
    let Ok(summary) = open.table(&["Product", "Metric", "Amount", "Currency"]) else {
        return Ok(None);
    };
    // The next table of the sheet starts after the lines of the summary: they alone carry a
    // figure and a currency.
    let found: BTreeSet<String> = summary
        .lines()
        .take_while(|line| line.text("Product") != "Product")
        .filter(|line| line.number("Amount").is_some())
        .map(|line| line.text("Currency"))
        .filter(|currency| !currency.is_empty())
        .collect();
    match found.iter().find(|currency| *currency != "EUR") {
        Some(other) => Err(invalid(format!(
            "Ce compte est en {other}. Vigie ne lit que les comptes XTB en euros."
        ))),
        None => Ok(found.into_iter().next()),
    }
}

fn positions_of(open: &Sheet, account: &str) -> Result<Vec<BrokerPosition>, AppError> {
    let table = open.table(&[
        "Instrument/Position",
        "Ticker",
        "Category",
        "Type",
        "Volume",
    ])?;
    let mut positions = Vec::new();
    for line in table.lines() {
        // One line per instrument, without a type, then one line per purchase still open.
        if line.text("Ticker").is_empty() || !line.text("Type").is_empty() {
            continue;
        }
        let category = line.text("Category");
        if category == CFD {
            continue;
        }
        let quantity = line.number("Volume").filter(|quantity| *quantity > 0.0);
        let (Some(nature), Some(quantity)) = (nature_of(&category), quantity) else {
            return Err(unreadable(OPEN, &line));
        };
        positions.push(BrokerPosition {
            account: account.to_owned(),
            instrument: InstrumentRef {
                isin: None,
                code: line.text("Ticker"),
                name: line.text("Instrument/Position"),
                nature,
            },
            quantity,
        });
    }
    Ok(positions)
}

/// `None` for a category never seen: it might be a leveraged product.
fn nature_of(category: &str) -> Option<Nature> {
    match category {
        "STOCK" => Some(Nature::Stock),
        "ETF" => Some(Nature::Etf),
        "ETC" | "ETN" => Some(Nature::Other),
        _ => None,
    }
}

fn unreadable(sheet: &str, line: &Line) -> AppError {
    invalid(format!(
        "La ligne {} de la feuille « {sheet} » n'est pas comprise. Rien n'est importé, pour ne pas fausser tes positions.",
        line.number
    ))
}

fn operations_of(cash: &Sheet, account: &str) -> Result<(OperationsRead, SetAside), AppError> {
    let table = cash.table(&[
        "Type",
        "Instrument",
        "Ticker",
        "Category",
        "Time",
        "Amount",
        "ID",
        "Comment",
    ])?;
    let mut read = OperationsRead::default();
    let mut set_aside = SetAside::default();
    let mut withheld = Vec::new();
    let mut seen = BTreeSet::new();
    let mut sum = 0.0;
    let mut total = None;
    for line in table.lines() {
        let broker_type = line.text("Type");
        if broker_type == "Total" {
            total = line.number("Amount");
            break;
        }
        let (Some(ts), Some(amount)) =
            (line.number("Time").and_then(seconds), line.number("Amount"))
        else {
            return Err(unreadable(CASH, &line));
        };
        let id = line.text("ID");
        if broker_type.is_empty() || id.is_empty() || !seen.insert(id.clone()) {
            return Err(unreadable(CASH, &line));
        }
        sum += amount;
        // The same symbol may be owned and traded as a CFD: only the category tells.
        if line.text("Category") == CFD {
            set_aside.lines += 1;
            set_aside.result += amount;
            continue;
        }
        let instrument = instrument_of(&line);
        let mut operation = BrokerOperation {
            id: format!("xtb:{account}:{id}"),
            account: account.to_owned(),
            ts,
            kind: Kind::Ignore,
            flow: Flow::Other,
            broker_type: broker_type.clone(),
            instrument,
            quantity: None,
            price: None,
            amount: amount.abs(),
            fee: 0.0,
            tax: 0.0,
            raw: serde_json::Value::Object(line.json()).to_string(),
        };
        let comment = line.text("Comment");
        match broker_type.as_str() {
            "Stock purchase" | "Stocks/ETF sale" => {
                let buys = broker_type == "Stock purchase";
                let known = nature_of(&line.text("Category")).is_some();
                let quantity = traded(&comment, if buys { "OPEN" } else { "CLOSE" });
                let signed = if buys { amount < 0.0 } else { amount > 0.0 };
                let (Some(quantity), Some(_), true, true) =
                    (quantity, &operation.instrument, known, signed)
                else {
                    return Err(unreadable(CASH, &line));
                };
                operation.kind = if buys { Kind::Buy } else { Kind::Sell };
                operation.flow = Flow::None;
                operation.quantity = Some(quantity);
                // The comment gives the price in the currency of the exchange.
                operation.price = Some(amount.abs() / quantity);
            }
            "Dividend" if amount > 0.0 && operation.instrument.is_some() => {
                operation.kind = Kind::Dividend;
                operation.flow = Flow::None;
            }
            // Joined to its dividend below, once every line is read.
            "Withholding tax" => {
                operation.tax = -amount;
                withheld.push(operation);
                continue;
            }
            // Debited days after the order, by the operation of another file maybe: a line of
            // its own, so that an operation already imported never changes (D5).
            "SEC fee" | "Tax IFTT" => operation.fee = -amount,
            "Free funds interest" => operation.flow = Flow::Interest,
            // « PEA deposit » leaves this account for the PEA: the sign tells the way.
            "Deposit" | "Withdrawal" | "PEA deposit" | "PEA return full" => {
                operation.flow = if amount < 0.0 {
                    Flow::Withdrawal
                } else {
                    Flow::Deposit
                };
            }
            // A new name for a purchase or a sale would hide a movement of shares.
            _ if ["OPEN", "CLOSE"]
                .iter()
                .any(|way| traded(&comment, way).is_some()) =>
            {
                return Err(unreadable(CASH, &line));
            }
            _ => {
                read.unknown_types.insert(broker_type);
            }
        }
        read.operations.push(operation);
    }
    match total {
        None => {
            return Err(invalid(
                "Ce fichier est incomplet : le total des opérations manque. Exporte-le à nouveau.",
            ))
        }
        Some(total) if (total - sum).abs() > CENT => {
            return Err(invalid(
                "Le total écrit par XTB ne correspond pas aux opérations du fichier. Rien n'est importé.",
            ))
        }
        Some(_) => {}
    }
    for tax in withheld {
        join_withheld(&mut read, tax);
    }
    // XTB lists the latest first. The identifiers grow with time.
    read.operations
        .sort_by(|a, b| (a.ts, a.id.len(), &a.id).cmp(&(b.ts, b.id.len(), &b.id)));
    Ok((read, set_aside))
}

fn instrument_of(line: &Line) -> Option<InstrumentRef> {
    let code = line.text("Ticker");
    (!code.is_empty()).then(|| InstrumentRef {
        isin: None,
        code,
        name: line.text("Instrument"),
        nature: nature_of(&line.text("Category")).unwrap_or(Nature::Other),
    })
}

/// The amount of a dividend is what was received, and `tax` what was withheld. The two lines of
/// XTB carry the same instrument and the same second.
fn join_withheld(read: &mut OperationsRead, tax: BrokerOperation) {
    let code = |operation: &BrokerOperation| operation.instrument.as_ref().map(|i| i.code.clone());
    let dividend = read.operations.iter_mut().find(|operation| {
        operation.kind == Kind::Dividend
            && operation.ts == tax.ts
            && operation.tax == 0.0
            && code(operation) == code(&tax)
            && (0.0..=operation.amount).contains(&tax.tax)
    });
    match dividend {
        Some(dividend) => {
            dividend.amount -= tax.tax;
            dividend.tax = tax.tax;
            dividend.raw = format!("[{},{}]", dividend.raw, tax.raw);
        }
        None => {
            read.problems.push(format!(
                "Retenue à la source sans dividende correspondant ({})",
                code(&tax).unwrap_or_default()
            ));
            read.operations.push(tax);
        }
    }
}

/// The quantity of `OPEN BUY 5.5 @ 100`, `OPEN BUY AIR.FR 2 @ 150` or `CLOSE BUY 4/10 @ 422.2`
/// (4 of the 10 then held); `None` for anything else.
fn traded(comment: &str, way: &str) -> Option<f64> {
    let words: Vec<&str> = comment.split_whitespace().collect();
    let (quantity, price) = match words.as_slice() {
        [verb, "BUY", quantity, "@", price] if *verb == way => (quantity, price),
        [verb, "BUY", _, quantity, "@", price] if *verb == way => (quantity, price),
        _ => return None,
    };
    figure(price)?;
    match quantity.split_once('/') {
        Some((sold, held)) => {
            let (sold, held) = (figure(sold)?, figure(held)?);
            (way == "CLOSE" && sold <= held).then_some(sold)
        }
        None => figure(quantity),
    }
}

/// A strictly positive number written with digits and a point.
fn figure(text: &str) -> Option<f64> {
    let plain = text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let number: f64 = plain.then(|| text.parse().ok())??;
    (number.is_finite() && number > 0.0).then_some(number)
}

#[cfg(test)]
mod tests;
