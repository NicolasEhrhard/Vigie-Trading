//! The import of an export of XTB in two steps (PLAN-11 lot 110): `preview` says what would be
//! added and writes nothing, `commit` writes it in one transaction. The file is read again at
//! each step: nothing of it is kept in between, nor its name afterwards.

use std::collections::{BTreeMap, HashMap};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::DateTime;
use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::broker::catalogue::{self, XTB_CONNECTION};
use crate::broker::model::{AccountKind, BrokerAccount, BrokerOperation};
use crate::broker::{account_id, Family};
use crate::db::{connections, imports, repo};
use crate::domain::classify::{Flow, Kind};
use crate::error::AppError;

use super::matching::{self, Choice, Match, Title};
use super::workbook::invalid;
use super::{read, Statement};

/// The positions of a file are those of the moment it was made. A period that stops earlier would
/// leave out what was traded since.
const PERIOD_MARGIN_SECS: i64 = 86_400;
/// Quantities closer than this are the same.
const SAME_QUANTITY: f64 = 1e-6;
/// The new operations listed on the screen; the others are counted.
const LISTED: usize = 8;

/// A new operation, for the list of the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub ts: i64,
    pub kind: &'static str,
    pub flow: &'static str,
    pub name: Option<String>,
    pub quantity: Option<f64>,
    pub amount: f64,
    /// The type as XTB writes it.
    pub broker_type: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub buys: usize,
    pub sells: usize,
    pub dividends: usize,
    /// Deposits and withdrawals.
    pub transfers: usize,
    /// Interests, fees and what Vigie does not know.
    pub others: usize,
}

/// A quantity the operations do not explain.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    pub code: String,
    pub name: String,
    /// What XTB says is held.
    pub held: f64,
    /// What the operations give.
    pub computed: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleView {
    pub code: String,
    pub name: String,
    pub held: bool,
    pub found: Match,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub account: String,
    /// `None` for an account never seen: the user says what it is.
    pub account_kind: Option<String>,
    pub currency: Option<String>,
    /// Day of the first operation; `None` without any.
    pub first_day: Option<String>,
    pub last_day: String,
    pub counts: Counts,
    /// Operations of the file that Vigie does not have yet.
    pub new_count: usize,
    pub known_count: usize,
    pub new_lines: Vec<Line>,
    pub titles: Vec<TitleView>,
    pub cfd_lines: usize,
    pub cfd_result: f64,
    pub unknown_types: Vec<String>,
    pub problems: Vec<String>,
    pub gaps: Vec<Gap>,
}

/// The bytes of the file, as the screen sends them.
pub fn decode(content: &str) -> Result<Vec<u8>, AppError> {
    STANDARD
        .decode(content)
        .map_err(|_| invalid("Ce fichier n'a pas pu être lu."))
}

fn day(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0)
        .map(|at| at.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// The end of what the file covers: a period may be asked for beyond the day of the export.
fn end(statement: &Statement) -> i64 {
    statement.to.min(statement.positions_at)
}

fn read_current(bytes: &[u8]) -> Result<Statement, AppError> {
    let statement = read(bytes)?;
    if statement.positions_at - statement.to > PERIOD_MARGIN_SECS {
        return Err(invalid(
            "La période de ce fichier s'arrête avant le jour de l'export. Exporte-le à nouveau, avec une période qui va jusqu'à aujourd'hui.",
        ));
    }
    Ok(statement)
}

/// What XTB calls the same way means more on a PEA: its deposits count in its payments.
fn for_account(operations: &mut [BrokerOperation], kind: AccountKind) {
    if kind == AccountKind::Pea {
        for operation in operations.iter_mut().filter(|o| o.flow == Flow::Deposit) {
            operation.flow = Flow::PeaDeposit;
        }
    }
}

fn known_kind(conn: &Connection, account: &str) -> Result<Option<AccountKind>, AppError> {
    let accounts = repo::accounts_of(conn, XTB_CONNECTION)?;
    let mine = accounts.into_iter().find(|(id, _)| id == account);
    Ok(mine.and_then(|(_, kind)| AccountKind::of(&kind)))
}

/// The operations of the file Vigie does not have. Refused when one it has reads differently:
/// it would be counted twice, or a figure already shown would change (D5).
fn new_ones<'a>(
    conn: &Connection,
    operations: &'a [BrokerOperation],
) -> Result<Vec<&'a BrokerOperation>, AppError> {
    let mut new = Vec::new();
    for operation in operations {
        match imports::same_operation(conn, operation)? {
            None => new.push(operation),
            Some(true) => {}
            Some(false) => {
                return Err(invalid(format!(
                    "L'opération du {} ({}) n'est plus la même que dans Vigie. Rien n'est importé.",
                    day(operation.ts),
                    operation.broker_type
                )))
            }
        }
    }
    Ok(new)
}

/// Compares what the operations give, those of Vigie and those of the file, with the positions of
/// the file. Two symbols of one instrument (the same fund on two exchanges) count together once
/// their ISIN is known.
fn gaps(
    conn: &Connection,
    statement: &Statement,
    new: &[&BrokerOperation],
) -> Result<Vec<Gap>, AppError> {
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut found: BTreeMap<String, Gap> = BTreeMap::new();
    for title in matching::titles(statement) {
        let key = repo::isin_by_alias(conn, catalogue::XTB, &title.code)?
            .unwrap_or_else(|| title.code.clone());
        keys.insert(title.code.clone(), key.clone());
        found.entry(key).or_insert(Gap {
            code: title.code,
            name: title.name,
            held: 0.0,
            computed: 0.0,
        });
    }
    for position in &statement.positions {
        if let Some(gap) = found.get_mut(&keys[&position.instrument.code]) {
            gap.held += position.quantity;
        }
    }
    let account = account_id(XTB_CONNECTION, &statement.account);
    for (isin, quantity) in imports::quantities_at(conn, &account, statement.positions_at)? {
        let name = || {
            repo::instrument_get(conn, &isin)
                .ok()
                .flatten()
                .map(|i| i.name)
        };
        found
            .entry(isin.clone())
            .or_insert_with(|| Gap {
                code: isin.clone(),
                name: name().unwrap_or_else(|| isin.clone()),
                held: 0.0,
                computed: 0.0,
            })
            .computed += quantity;
    }
    for operation in new {
        let sign = match operation.kind {
            Kind::Buy => 1.0,
            Kind::Sell => -1.0,
            Kind::Dividend | Kind::Ignore => continue,
        };
        let (Some(instrument), Some(quantity)) = (&operation.instrument, operation.quantity) else {
            continue;
        };
        if let Some(gap) = found.get_mut(&keys[&instrument.code]) {
            gap.computed += sign * quantity;
        }
    }
    Ok(found
        .into_values()
        .filter(|gap| (gap.held - gap.computed).abs() > SAME_QUANTITY)
        .collect())
}

/// What the file would add. The ISINs are only those Vigie finds by itself: the search on the
/// internet comes after, while the user reads.
pub fn preview(conn: &Connection, bytes: &[u8]) -> Result<Preview, AppError> {
    let mut statement = read_current(bytes)?;
    let kind = known_kind(conn, &statement.account)?;
    if let Some(kind) = kind {
        for_account(&mut statement.operations.operations, kind);
    }
    let operations = &statement.operations.operations;
    let new = new_ones(conn, operations)?;
    let mut counts = Counts::default();
    for operation in &new {
        *match (operation.kind, operation.flow) {
            (Kind::Buy, _) => &mut counts.buys,
            (Kind::Sell, _) => &mut counts.sells,
            (Kind::Dividend, _) => &mut counts.dividends,
            (_, Flow::Deposit | Flow::PeaDeposit | Flow::Withdrawal) => &mut counts.transfers,
            _ => &mut counts.others,
        } += 1;
    }
    let titles = matching::titles(&statement)
        .into_iter()
        .map(|title| {
            let found = matching::from_vigie(conn, &title.code)?;
            Ok(TitleView {
                found: found.unwrap_or(Match::ToChoose {
                    candidates: Vec::new(),
                }),
                code: title.code,
                name: title.name,
                held: title.held,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let new_lines = new.iter().rev().take(LISTED).map(|operation| Line {
        ts: operation.ts,
        kind: operation.kind.as_str(),
        flow: operation.flow.as_str(),
        name: operation.instrument.as_ref().map(|i| i.name.clone()),
        quantity: operation.quantity,
        amount: operation.amount,
        broker_type: operation.broker_type.clone(),
    });
    Ok(Preview {
        account_kind: kind.map(|kind| kind.as_str().to_owned()),
        currency: statement.currency.clone(),
        first_day: operations.first().map(|operation| day(operation.ts)),
        last_day: day(end(&statement)),
        counts,
        new_count: new.len(),
        known_count: operations.len() - new.len(),
        new_lines: new_lines.collect(),
        titles,
        cfd_lines: statement.set_aside.lines,
        cfd_result: statement.set_aside.result,
        unknown_types: statement.operations.unknown_types.iter().cloned().collect(),
        problems: statement.operations.problems.clone(),
        gaps: gaps(conn, &statement, &new)?,
        account: statement.account,
    })
}

/// Adds what is new, all of it or nothing. Returns how many operations were added.
pub fn commit(
    conn: &mut Connection,
    bytes: &[u8],
    kind: Option<&str>,
    choices: &[Choice],
    now: i64,
) -> Result<usize, AppError> {
    let mut statement = read_current(bytes)?;
    let tx = conn.transaction()?;
    let known = known_kind(&tx, &statement.account)?;
    let kind = match (known, kind) {
        (Some(known), _) => known,
        (None, Some("CTO")) => AccountKind::Cto,
        (None, Some("PEA")) => AccountKind::Pea,
        (None, _) => return Err(invalid("Dis d'abord si ce compte est un CTO ou un PEA.")),
    };
    for_account(&mut statement.operations.operations, kind);

    connections::ensure(&tx, XTB_CONNECTION, catalogue::XTB, "XTB", "LIVE", now)?;
    let account = BrokerAccount {
        external_id: statement.account.clone(),
        kind,
        family: Family::Cash,
        currency: "EUR".into(),
        label: kind.as_str().into(),
    };
    repo::account_save(&tx, XTB_CONNECTION, &account)?;

    let titles: Vec<Title> = matching::titles(&statement);
    for choice in choices {
        let before = repo::isin_by_alias(&tx, catalogue::XTB, &choice.code)?;
        if let Some(before) = before.filter(|before| *before != choice.isin) {
            if imports::uses(&tx, XTB_CONNECTION, &before)? {
                return Err(invalid(format!(
                    "{} est déjà associé à {before} dans Vigie. Pour le changer, retire XTB puis importe tout l'historique.",
                    choice.code
                )));
            }
        }
    }
    matching::associate(&tx, &titles, choices)?;
    matching::with_isins(&tx, &mut statement)?;

    let new = new_ones(&tx, &statement.operations.operations)?;
    for operation in &new {
        repo::transaction_save(&tx, XTB_CONNECTION, operation)?;
    }
    let id = account_id(XTB_CONNECTION, &statement.account);
    // An export made before the last one read adds its operations, not its positions.
    if imports::positions_date(&tx, &id)?.is_none_or(|last| last <= statement.positions_at) {
        // One instrument under two symbols is one line.
        let mut held: BTreeMap<&str, f64> = BTreeMap::new();
        for position in &statement.positions {
            if let Some(isin) = position.instrument.isin.as_deref() {
                *held.entry(isin).or_default() += position.quantity;
            }
        }
        let rows: Vec<(String, String, f64)> = held
            .into_iter()
            .map(|(isin, quantity)| (statement.account.clone(), isin.to_owned(), quantity))
            .collect();
        let accounts = [statement.account.clone()];
        repo::positions_write(
            &tx,
            XTB_CONNECTION,
            &accounts,
            &rows,
            statement.positions_at,
        )?;
    }
    let from = statement
        .operations
        .operations
        .first()
        .map_or(statement.from, |operation| operation.ts);
    imports::record(
        &tx,
        &imports::FileImport {
            connection: XTB_CONNECTION.into(),
            account: id,
            from: day(from),
            to: day(end(&statement)),
            positions_at: statement.positions_at,
            imported_at: now,
            fingerprint: Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            added: new.len(),
        },
    )?;
    let added = new.len();
    tx.commit()?;
    Ok(added)
}

#[cfg(test)]
mod tests;
