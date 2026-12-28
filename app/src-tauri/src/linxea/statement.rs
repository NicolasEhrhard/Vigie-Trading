//! What the « Relevé de Situation » says of a contract: its situation, the price paid for what it
//! holds, and every operation since it was opened. The name and the address at its head are never
//! read. The rules are in `docs/linxea.md`.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};

use super::pdf::{self, Row};
use crate::db::insurance::Statement;
use crate::domain::insurance::{Kind, Line, Movement, OpKind, Operation, Units};
use crate::error::AppError;
use crate::workbook::invalid;
use crate::xtb::matching::is_isin;

/// The names of the supports start at the left of this.
const NAMES: f64 = 100.0;
/// A part of a name written on two lines is this close to the line of its figures.
const WRAPPED: f64 = 7.0;
/// Units are written with five decimals.
const SAME_UNITS: f64 = 0.000_05;
const SAME_AMOUNT: f64 = 0.021;

/// The statement of one contract.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub number: String,
    pub product: String,
    /// The day the contract took effect.
    pub opened_on: NaiveDate,
    pub statement: Statement,
    /// The oldest first.
    pub operations: Vec<Operation>,
}

fn not_a_statement() -> AppError {
    invalid("Ce fichier n'est pas un « Relevé de Situation » de Linxea. Rien n'est ajouté.")
}

fn refused(why: impl std::fmt::Display) -> AppError {
    invalid(format!("{why} Rien n'est ajouté."))
}

/// `1 234,56` or `-0,06599`, with any kind of space.
fn number_of(text: &str) -> Option<f64> {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            ',' => '.',
            '−' => '-',
            other => other,
        })
        .collect();
    cleaned.parse().ok().filter(|value: &f64| value.is_finite())
}

fn euros_of(text: &str) -> Option<f64> {
    number_of(text.strip_suffix('€')?)
}

fn day_of(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%d/%m/%Y")
        .ok()
        .filter(|day| day.year() >= 1990)
}

/// `3 mars 2026`, in any case.
fn long_day(text: &str) -> Option<NaiveDate> {
    const MONTHS: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    let mut words = text.split_whitespace();
    let day = words.next()?.trim_end_matches("er").parse().ok()?;
    let month = words.next()?.to_lowercase();
    let month = MONTHS.iter().position(|one| *one == month)? as u32 + 1;
    let year = words.next()?.parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day).filter(|day| day.year() >= 1990)
}

/// The figures of a line, told apart by how they are written.
#[derive(Default)]
struct Figures {
    euros: Vec<f64>,
    plain: Vec<f64>,
    days: Vec<NaiveDate>,
    percent: bool,
}

fn figures(row: &Row) -> Figures {
    let mut found = Figures::default();
    for cell in &row.cells {
        if let Some(value) = euros_of(&cell.text) {
            found.euros.push(value);
        } else if let Some(day) = day_of(&cell.text) {
            found.days.push(day);
        } else if let Some(share) = cell.text.strip_suffix('%') {
            // The head of a column of shares says « % » alone.
            found.percent |= number_of(share).is_some();
        } else if let Some(value) = number_of(&cell.text).filter(|_| cell.x >= NAMES) {
            found.plain.push(value);
        }
    }
    found
}

fn text_of(row: &Row) -> String {
    let cells: Vec<&str> = row.cells.iter().map(|cell| cell.text.as_str()).collect();
    cells.join(" ")
}

fn name_cells(row: &Row) -> impl Iterator<Item = &str> {
    row.cells
        .iter()
        .filter(|cell| cell.x < NAMES && !cell.text.starts_with('*'))
        .map(|cell| cell.text.as_str())
}

/// The name of the support of the line `at`, and its ISIN. A long name is written around the
/// line of its figures; `taken` are the lines that have figures of their own.
fn support_of(rows: &[&Row], at: usize, taken: &[usize]) -> (String, Option<String>) {
    let anchor = rows[at];
    let parts: Vec<&str> = rows
        .iter()
        .enumerate()
        .filter(|(i, row)| {
            *i == at
                || (!taken.contains(i)
                    && row.page == anchor.page
                    && (row.y - anchor.y).abs() <= WRAPPED)
        })
        .flat_map(|(_, row)| name_cells(row))
        .collect();
    let written = parts.join(" ");
    if let Some((name, code)) = written
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
    {
        if is_isin(code) {
            return (name.trim().to_string(), Some(code.to_string()));
        }
    }
    (written, None)
}

/// The same support from one table to another.
fn key(name: &str, isin: &Option<String>) -> String {
    isin.clone().unwrap_or_else(|| name.to_string())
}

/// What a line of the situation holds, before its price paid is known.
struct Held {
    name: String,
    isin: Option<String>,
    units: Option<Units>,
    value: f64,
}

fn situation(rows: &[&Row]) -> Result<(Vec<Held>, f64), AppError> {
    let anchors: Vec<usize> = (0..rows.len())
        .filter(|i| figures(rows[*i]).percent)
        .collect();
    let mut held = Vec::new();
    for &at in &anchors {
        let found = figures(rows[at]);
        let (name, isin) = support_of(rows, at, &anchors);
        if name.is_empty() {
            return Err(refused("Une ligne de la situation n'a pas de nom."));
        }
        let (units, value) = match (&found.euros[..], &found.plain[..], &found.days[..]) {
            (&[price, value], &[count], &[day]) if price > 0.0 && count >= 0.0 => {
                if (count * price - value).abs() > count * 0.005 + 0.011 {
                    return Err(refused(format!(
                        "Les parts et la valeur de part ne donnent pas la valeur de « {name} »."
                    )));
                }
                (Some(Units { count, price, day }), value)
            }
            (&[value], &[], _) => (None, value),
            _ => return Err(refused(format!("La ligne de « {name} » est illisible."))),
        };
        held.push(Held {
            name,
            isin,
            units,
            value,
        });
    }
    let total = rows
        .iter()
        .find(|row| text_of(row).starts_with("Montant de la valeur atteinte"))
        .and_then(|row| figures(row).euros.last().copied())
        .ok_or_else(not_a_statement)?;
    let sum: f64 = held.iter().map(|line| line.value).sum();
    if (sum - total).abs() > SAME_AMOUNT {
        return Err(refused(
            "Les supports lus ne donnent pas la valeur atteinte du contrat.",
        ));
    }
    Ok((held, total))
}

/// The average price paid for one unit, by support.
fn costs(rows: &[&Row]) -> BTreeMap<String, f64> {
    let anchors: Vec<usize> = (0..rows.len())
        .filter(|i| figures(rows[*i]).percent && !figures(rows[*i]).euros.is_empty())
        .collect();
    anchors
        .iter()
        .filter_map(|&at| {
            let paid = *figures(rows[at]).euros.first()?;
            let (name, isin) = support_of(rows, at, &anchors);
            (paid > 0.0).then(|| (key(&name, &isin), paid))
        })
        .collect()
}

/// The label of an operation and its gross amount, when the line is the head of one.
fn head_of(row: &Row) -> Option<Result<(String, NaiveDate, f64), AppError>> {
    let after = |start: &str| {
        row.cells
            .iter()
            .find_map(|cell| cell.text.strip_prefix(start))
            .map(|rest| rest.trim_start_matches([' ', ':', '\u{a0}']))
    };
    let day = after("Date de valeur")?;
    let gross = after("Montant brut")?;
    let label = name_cells(row).collect::<Vec<_>>().join(" ");
    Some(match (day_of(day), euros_of(gross)) {
        (Some(day), Some(gross)) if !label.is_empty() => Ok((label, day, gross)),
        _ => Err(refused("Une opération est illisible.")),
    })
}

fn kind_of(label: &str, day: NaiveDate) -> Result<OpKind, AppError> {
    let lower = label.to_lowercase();
    if lower.starts_with("versement") {
        Ok(OpKind::Deposit)
    } else if lower.starts_with("arbitrage") {
        Ok(OpKind::Switch)
    } else if lower.starts_with("frais de gestion") {
        Ok(OpKind::Fee)
    } else {
        Err(refused(format!(
            "Opération inconnue : « {label} », du {}.",
            day.format("%d/%m/%Y")
        )))
    }
}

fn movement_of(rows: &[&Row], at: usize, anchors: &[usize]) -> Result<Movement, AppError> {
    let found = figures(rows[at]);
    let (name, isin) = support_of(rows, at, anchors);
    let unreadable = || refused(format!("Un mouvement de « {name} » est illisible."));
    let [day] = found.days[..] else {
        return Err(unreadable());
    };
    let (amount, price, units) = match (&found.euros[..], &found.plain[..]) {
        (&[amount], &[]) => (amount, None, None),
        (&[amount, price], &[units]) if price > 0.0 => {
            // The price is rounded to the cent, and so is the amount.
            if (units * price - amount).abs() > units.abs() * 0.005 + 0.011 {
                return Err(refused(format!(
                    "Les parts et la valeur de part ne donnent pas un montant de « {name} »."
                )));
            }
            (amount, Some(price), Some(units))
        }
        _ => return Err(unreadable()),
    };
    if name.is_empty() {
        return Err(refused("Un mouvement n'a pas de support."));
    }
    Ok(Movement {
        name,
        isin,
        amount,
        price,
        units,
        day,
    })
}

/// Whether the movements of an operation add up to what it says.
fn balanced(operation: &Operation) -> bool {
    let net: f64 = operation.movements.iter().map(|one| one.amount).sum();
    let room = SAME_AMOUNT * operation.movements.len() as f64;
    !operation.movements.is_empty()
        && match operation.kind {
            // What is taken on a payment leaves less than was paid, never more.
            OpKind::Deposit => net > 0.0 && net <= operation.gross + room,
            OpKind::Switch => net.abs() <= room,
            OpKind::Fee => (net - operation.gross).abs() <= room,
        }
}

fn operations(rows: &[&Row]) -> Result<Vec<Operation>, AppError> {
    let heads: Vec<usize> = (0..rows.len())
        .filter(|i| head_of(rows[*i]).is_some())
        .collect();
    let anchors: Vec<usize> = (0..rows.len())
        .filter(|i| {
            let found = figures(rows[*i]);
            !heads.contains(i) && !(found.euros.is_empty() && found.days.is_empty())
        })
        .collect();
    let mut found: Vec<Operation> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if let Some(head) = head_of(row) {
            let (label, day, gross) = head?;
            found.push(Operation {
                day,
                kind: kind_of(&label, day)?,
                label,
                gross,
                movements: Vec::new(),
            });
        } else if anchors.contains(&i) {
            let movement = movement_of(rows, i, &anchors)?;
            found
                .last_mut()
                .ok_or_else(|| refused("Un mouvement n'a pas d'opération."))?
                .movements
                .push(movement);
        }
    }
    if let Some(wrong) = found.iter().find(|one| !balanced(one)) {
        return Err(refused(format!(
            "Les montants de « {} », du {}, ne tombent pas juste.",
            wrong.label,
            wrong.day.format("%d/%m/%Y")
        )));
    }
    if found.is_empty() {
        return Err(refused("Ce relevé ne liste aucune opération."));
    }
    // The order of the file for a same day.
    found.sort_by_key(|one| one.day);
    Ok(found)
}

/// The units of the operations must be those of the situation, support by support (D3).
fn check_units(held: &[Held], operations: &[Operation]) -> Result<(), AppError> {
    let mut left: BTreeMap<String, (f64, &str)> = BTreeMap::new();
    for movement in operations.iter().flat_map(|one| &one.movements) {
        if let Some(units) = movement.units {
            let entry = left
                .entry(key(&movement.name, &movement.isin))
                .or_insert((0.0, &movement.name));
            entry.0 += units;
        }
    }
    for line in held {
        if let Some(units) = line.units {
            let entry = left
                .entry(key(&line.name, &line.isin))
                .or_insert((0.0, &line.name));
            entry.0 -= units.count;
        }
    }
    match left.values().find(|(rest, _)| rest.abs() > SAME_UNITS) {
        Some((_, name)) => Err(refused(format!(
            "Les opérations ne redonnent pas les parts de « {name} »."
        ))),
        None => Ok(()),
    }
}

/// The statement gives no category (D8).
fn category(name: &str, units: Option<Units>) -> Kind {
    let first = name.split_whitespace().next().unwrap_or_default();
    if units.is_none() {
        Kind::Euro
    } else if first.eq_ignore_ascii_case("SCPI") || first.eq_ignore_ascii_case("SCI") {
        Kind::RealEstate
    } else {
        Kind::Fund
    }
}

/// Reads the lines of a statement. `today` refuses a day that is not there yet.
pub fn parse(rows: &[Row], today: NaiveDate) -> Result<Read, AppError> {
    let mut product = None;
    let mut number = None;
    let mut opened_on = None;
    let mut stated_on = None;
    let mut sections: [Vec<&Row>; 3] = Default::default();
    let mut section = None;
    for row in rows {
        let text = text_of(row);
        if let Some(day) = text.strip_prefix("SITUATION AU ") {
            stated_on = long_day(day);
            section = Some(0);
        } else if text.starts_with("PRIX DE REVIENT MOYEN AU") {
            section = Some(1);
        } else if text.starts_with("Valeur de rachat") || text.starts_with("Toujours attentifs") {
            section = None;
        } else if text.starts_with("DÉTAIL DES OPÉRATIONS") {
            section = Some(2);
        } else if let Some(at) = section {
            sections[at].push(row);
        } else if let Some(found) = text.strip_prefix("Votre numéro de contrat") {
            number = Some(found.trim_start_matches([' ', ':', '\u{a0}']).to_string());
        } else if let Some(found) = text.strip_prefix("Votre contrat ") {
            product.get_or_insert_with(|| found.replace("LINXEA", "Linxea"));
        } else if text.starts_with("Date d") && text.contains("effet") {
            opened_on = text.split_once(':').and_then(|(_, day)| long_day(day));
        }
    }
    let [situation_rows, cost_rows, operation_rows] = sections;
    let (Some(product), Some(number), Some(opened_on), Some(stated_on)) =
        (product, number, opened_on, stated_on)
    else {
        return Err(not_a_statement());
    };
    if number.is_empty() || operation_rows.is_empty() {
        return Err(not_a_statement());
    }
    let (held, _) = situation(&situation_rows)?;
    let operations = operations(&operation_rows)?;
    check_units(&held, &operations)?;
    let paid = costs(&cost_rows);
    let day = held
        .iter()
        .filter_map(|line| line.units.map(|units| units.day))
        .max()
        .unwrap_or(stated_on);
    let late = |one: NaiveDate| one > today;
    if late(stated_on) || late(day) || late(opened_on) || operations.iter().any(|one| late(one.day))
    {
        return Err(refused("Ce relevé porte une date à venir."));
    }
    let lines = held
        .into_iter()
        .map(|line| Line {
            kind: category(&line.name, line.units),
            cost: paid
                .get(&key(&line.name, &line.isin))
                .copied()
                .filter(|_| line.units.is_some()),
            name: line.name,
            isin: line.isin,
            units: line.units,
            amount: line.value,
        })
        .collect();
    Ok(Read {
        number,
        product,
        opened_on,
        statement: Statement { day, lines },
        operations,
    })
}

/// Reads a statement, or refuses it whole with a sentence for the user.
pub fn read(bytes: &[u8], today: NaiveDate) -> Result<Read, AppError> {
    parse(&pdf::rows(bytes)?, today)
}

#[cfg(test)]
mod tests;
