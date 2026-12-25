//! The sheets of an Excel file as plain rows, and the tables found in them by their headers.

use std::collections::BTreeMap;
use std::io::Cursor;

use calamine::{DataRef, Reader, Xlsx};

use crate::error::AppError;

/// Several times the size of years of history.
const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_CELLS: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
}

impl Value {
    /// The value as text; an identifier written as a number has no decimals.
    pub fn text(&self) -> String {
        match self {
            Value::Text(text) => text.trim().to_owned(),
            Value::Number(number) => number.to_string(),
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(number) => Some(*number).filter(|number| number.is_finite()),
            Value::Text(_) => None,
        }
    }
}

/// The filled cells of a row, by column. An empty text is not a filled cell.
type Row = BTreeMap<u32, Value>;

/// The rows of a sheet, with their number in Excel (from 1).
pub struct Sheet {
    /// Whose export it is, to name it in a message.
    broker: &'static str,
    name: String,
    rows: Vec<(u32, Row)>,
}

pub fn invalid(message: impl Into<String>) -> AppError {
    AppError::Invalid(message.into())
}

/// The sheets of `wanted`, in that order, of an export of `broker`. Cells are read one by one: a single cell written very
/// far away must not allocate the whole grid.
pub fn sheets(broker: &'static str, bytes: &[u8], wanted: &[&str]) -> Result<Vec<Sheet>, AppError> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid(format!(
            "Ce fichier est trop gros pour un export de {broker} (20 Mo au plus)."
        )));
    }
    let foreign = || invalid(format!("Ce fichier n'est pas un export Excel de {broker}."));
    let damaged = |_| invalid("Ce fichier Excel est abîmé ou incomplet. Exporte-le à nouveau.");
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|_| foreign())?;
    let names = book.sheet_names();
    if wanted
        .iter()
        .any(|name| !names.iter().any(|found| found == name))
    {
        return Err(foreign());
    }
    let mut cells = 0;
    let mut sheets = Vec::new();
    for name in wanted {
        let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
        let mut reader = book.worksheet_cells_reader(name).map_err(damaged)?;
        while let Some(cell) = reader.next_cell().map_err(damaged)? {
            cells += 1;
            if cells > MAX_CELLS {
                return Err(invalid("Ce fichier contient trop de cellules."));
            }
            let (row, column) = cell.get_position();
            let value = match cell.get_value() {
                DataRef::Int(number) => Value::Number(*number as f64),
                DataRef::Float(number) => Value::Number(*number),
                DataRef::DateTime(date) => Value::Number(date.as_f64()),
                DataRef::String(text) if !text.trim().is_empty() => Value::Text(text.clone()),
                DataRef::SharedString(text) if !text.trim().is_empty() => {
                    Value::Text((*text).to_owned())
                }
                _ => continue,
            };
            rows.entry(row + 1).or_default().insert(column, value);
        }
        sheets.push(Sheet {
            broker,
            name: (*name).to_owned(),
            rows: rows.into_iter().collect(),
        });
    }
    Ok(sheets)
}

impl Sheet {
    /// The value written to the right of a label of the first column.
    pub fn labelled(&self, label: &str) -> Option<&Value> {
        self.rows
            .iter()
            .find(|(_, row)| row.get(&0).is_some_and(|value| value.text() == label))
            .and_then(|(_, row)| row.get(&1))
    }

    /// The table whose headers hold all of `columns`, wherever it starts and in any order.
    pub fn table(&self, columns: &[&str]) -> Result<Table<'_>, AppError> {
        let missing = |row: &Row| -> Vec<String> {
            columns
                .iter()
                .filter(|name| !row.values().any(|value| value.text() == **name))
                .map(|name| format!("« {name} »"))
                .collect()
        };
        let (index, absent) = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, (_, row))| (index, missing(row)))
            .min_by_key(|(_, absent)| absent.len())
            .unwrap_or_else(|| (0, missing(&Row::new())));
        if !absent.is_empty() {
            return Err(invalid(format!(
                "Colonne absente de la feuille « {} » : {}. {} a peut-être changé son export.",
                self.name,
                absent.join(", "),
                self.broker
            )));
        }
        let headers = self.rows[index]
            .1
            .iter()
            .map(|(column, value)| (value.text(), *column))
            .collect();
        Ok(Table {
            headers,
            rows: &self.rows[index + 1..],
        })
    }
}

pub struct Table<'a> {
    headers: BTreeMap<String, u32>,
    rows: &'a [(u32, Row)],
}

impl<'a> Table<'a> {
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.rows.iter().map(|(number, row)| Line {
            number: *number,
            headers: &self.headers,
            row,
        })
    }
}

/// A row of a table, read by the names of its columns.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    /// The number of the row in Excel, to name it in a message.
    pub number: u32,
    headers: &'a BTreeMap<String, u32>,
    row: &'a Row,
}

impl Line<'_> {
    fn value(&self, column: &str) -> Option<&Value> {
        self.row.get(self.headers.get(column)?)
    }

    /// Empty when the cell is.
    pub fn text(&self, column: &str) -> String {
        self.value(column).map(Value::text).unwrap_or_default()
    }

    pub fn number(&self, column: &str) -> Option<f64> {
        self.value(column)?.number()
    }

    /// The row as the file gives it, kept for audit.
    pub fn json(&self) -> serde_json::Map<String, serde_json::Value> {
        self.headers
            .keys()
            .filter_map(|name| {
                let value = match self.value(name)? {
                    Value::Text(text) => text.as_str().into(),
                    Value::Number(number) => (*number).into(),
                };
                Some((name.clone(), value))
            })
            .collect()
    }
}
