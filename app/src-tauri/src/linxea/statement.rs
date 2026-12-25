//! What the export says of each contract. The names of the holders are never read. The rules are
//! in `docs/linxea.md`.

use chrono::{Datelike, NaiveDate};

use crate::db::insurance::Statement;
use crate::domain::insurance::{Kind, Line, Units};
use crate::error::AppError;
use crate::workbook::{self, invalid, sheets};
use crate::xtb::matching::is_isin;

const BROKER: &str = "Linxea";
const SHEET: &str = "Tous les comptes";
const NUMBER: &str = "N° Contrat";
const PRODUCT: &str = "Produit";
const CATEGORY: &str = "Catégorie";
const SUBCATEGORY: &str = "Sous-catégorie";
const NAME: &str = "Nom du support";
const ISIN: &str = "ISIN";
const UNITS: &str = "Nbre de parts";
const PRICE: &str = "Dernière cotation";
const DAY: &str = "Date";
const AMOUNT: &str = "Somme en Compte";
const COST: &str = "Prix de Revient Moyen";
const COLUMNS: [&str; 11] = [
    NUMBER,
    PRODUCT,
    CATEGORY,
    SUBCATEGORY,
    NAME,
    ISIN,
    UNITS,
    PRICE,
    DAY,
    AMOUNT,
    COST,
];

/// The export of one contract.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub number: String,
    pub product: String,
    pub statement: Statement,
}

/// Reads an export, or refuses it whole with a sentence for the user. `today` refuses a day that
/// is not there yet: it would pass for the latest statement for good.
pub fn read(bytes: &[u8], today: NaiveDate) -> Result<Vec<Read>, AppError> {
    let sheets = sheets(BROKER, bytes, &[SHEET])?;
    let table = sheets[0].table(&COLUMNS)?;
    let mut contracts: Vec<Read> = Vec::new();
    for row in table.lines() {
        let number = row.text(NUMBER);
        if number.is_empty() {
            return Err(unreadable(&row, NUMBER));
        }
        let (line, day) = line_of(&row, today)?;
        let at = contracts
            .iter()
            .position(|contract| contract.number == number)
            .unwrap_or_else(|| {
                contracts.push(Read {
                    number,
                    product: Some(row.text(PRODUCT))
                        .filter(|product| !product.is_empty())
                        .unwrap_or_else(|| "Assurance vie".into()),
                    statement: Statement {
                        day: NaiveDate::MIN,
                        lines: Vec::new(),
                    },
                });
                contracts.len() - 1
            });
        let statement = &mut contracts[at].statement;
        statement.day = statement.day.max(day.unwrap_or(NaiveDate::MIN));
        statement.lines.push(line);
    }
    if contracts.is_empty() {
        return Err(invalid("Ce fichier ne contient aucun support."));
    }
    if contracts
        .iter()
        .any(|contract| contract.statement.day == NaiveDate::MIN)
    {
        return Err(invalid(
            "Ce fichier ne donne aucune date de cotation : Vigie ne peut pas dater le relevé.",
        ));
    }
    Ok(contracts)
}

fn unreadable(row: &workbook::Line<'_>, column: &str) -> AppError {
    invalid(format!(
        "La ligne {} est illisible (« {column} »). Rien n'est ajouté.",
        row.number
    ))
}

/// A figure, whether the cell holds a number or its text; `None` for an empty cell.
fn figure(row: &workbook::Line<'_>, column: &str) -> Result<Option<f64>, AppError> {
    if let Some(number) = row.number(column) {
        return Ok(Some(number));
    }
    let text: String = row
        .text(column)
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse()
        .ok()
        .filter(|number: &f64| number.is_finite())
        .map(Some)
        .ok_or_else(|| unreadable(row, column))
}

/// `jj/mm/aaaa`; `None` for an empty cell.
fn day_of(row: &workbook::Line<'_>, today: NaiveDate) -> Result<Option<NaiveDate>, AppError> {
    let text = row.text(DAY);
    if text.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(&text, "%d/%m/%Y")
        .ok()
        .filter(|day| day.year() >= 1990 && *day <= today)
        .map(Some)
        .ok_or_else(|| unreadable(row, DAY))
}

fn kind_of(row: &workbook::Line<'_>) -> Kind {
    let category = format!("{} {}", row.text(CATEGORY), row.text(SUBCATEGORY)).to_lowercase();
    let word = |wanted: &str| {
        category
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == wanted)
    };
    if category.contains("immobili") || ["scpi", "sci", "opci"].into_iter().any(word) {
        Kind::RealEstate
    } else if category.contains("fonds en euro") || category.contains("fonds euro") {
        Kind::Euro
    } else {
        Kind::Fund
    }
}

/// A line and the day of its price.
fn line_of(
    row: &workbook::Line<'_>,
    today: NaiveDate,
) -> Result<(Line, Option<NaiveDate>), AppError> {
    let name = row.text(NAME);
    if name.is_empty() {
        return Err(unreadable(row, NAME));
    }
    let positive = |column| match figure(row, column)? {
        Some(number) if number < 0.0 => Err(unreadable(row, column)),
        other => Ok(other),
    };
    let amount = positive(AMOUNT)?.ok_or_else(|| unreadable(row, AMOUNT))?;
    let (count, price, day) = (positive(UNITS)?, positive(PRICE)?, day_of(row, today)?);
    let units = match (count, price, day) {
        (Some(count), Some(price), Some(day)) if price > 0.0 => {
            // The price is rounded to the cent in the file, and so is the amount.
            if (count * price - amount).abs() > count * 0.005 + 0.011 {
                return Err(invalid(format!(
                    "Ligne {} : les parts et la valeur de part ne donnent pas le montant de « {name} ». Rien n'est ajouté.",
                    row.number
                )));
            }
            Some(Units { count, price, day })
        }
        // Only an amount, as a fund in euros may be written.
        (None, None, _) => None,
        (None, _, _) => return Err(unreadable(row, UNITS)),
        (_, None | Some(_), Some(_)) => return Err(unreadable(row, PRICE)),
        (_, _, None) => return Err(unreadable(row, DAY)),
    };
    let kind = match kind_of(row) {
        // Nothing of it can follow a market.
        Kind::Fund if units.is_none() => Kind::Euro,
        kind => kind,
    };
    let cost = positive(COST)?.filter(|cost| *cost > 0.0 && units.is_some());
    let line = Line {
        name,
        isin: Some(row.text(ISIN)).filter(|isin| is_isin(isin)),
        kind,
        units,
        amount,
        cost,
    };
    Ok((line, day))
}

#[cfg(test)]
mod tests;
