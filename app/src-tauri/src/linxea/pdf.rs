//! The text of a PDF, line by line: what the statement needs and no more. The statement is made of
//! plain strings of a standard font, each placed by itself; a file written otherwise is refused.

use lopdf::content::Content;
use lopdf::{Document, Object};

use crate::error::AppError;
use crate::workbook::invalid;

/// A string and where it starts, from the left edge of its page.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub x: f64,
    pub text: String,
}

/// The strings of a same line of a page, from left to right.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub page: u32,
    /// From the bottom of the page.
    pub y: f64,
    pub cells: Vec<Cell>,
}

/// Two strings this close in height are on the same line.
const SAME_LINE: f64 = 1.0;

fn unreadable() -> AppError {
    invalid("Ce PDF n'a pas pu être lu. Télécharge à nouveau le Relevé de Situation depuis ton espace Linxea.")
}

/// The characters of WinAnsi that Latin-1 has not.
fn win_ansi(byte: u8) -> char {
    match byte {
        0x80 => '€',
        0x85 => '…',
        0x8C => 'Œ',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x96 => '–',
        0x97 => '—',
        0x9C => 'œ',
        other => char::from(other),
    }
}

fn number(object: &Object) -> f64 {
    match object {
        Object::Integer(value) => *value as f64,
        Object::Real(value) => f64::from(*value),
        _ => 0.0,
    }
}

/// `[a b c d e f]`, as a PDF writes a transformation.
type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn matrix(operands: &[Object]) -> Matrix {
    let mut found = IDENTITY;
    for (into, value) in found.iter_mut().zip(operands) {
        *into = number(value);
    }
    found
}

/// `first` then `second`.
fn then(first: Matrix, second: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = first;
    let [g, h, i, j, k, l] = second;
    [
        a * g + b * i,
        a * h + b * j,
        c * g + d * i,
        c * h + d * j,
        e * g + f * i + k,
        e * h + f * j + l,
    ]
}

/// The strings of a content, each with its place: `(x, y, text)`.
fn strings(content: &Content) -> Vec<(f64, f64, String)> {
    let mut found: Vec<(f64, f64, String)> = Vec::new();
    let mut ground = IDENTITY;
    let mut saved = Vec::new();
    let mut line = IDENTITY;
    let mut leading = 0.0;
    // Whether the next string goes on where the last one stopped.
    let mut follows = false;
    for operation in &content.operations {
        let operands = &operation.operands;
        let next_line = |line: &mut Matrix, x: f64, y: f64| {
            *line = then([1.0, 0.0, 0.0, 1.0, x, y], *line);
        };
        match operation.operator.as_str() {
            "q" => saved.push(ground),
            "Q" => ground = saved.pop().unwrap_or(IDENTITY),
            "cm" => ground = then(matrix(operands), ground),
            "BT" => line = IDENTITY,
            "Tm" => line = matrix(operands),
            "Td" | "TD" => {
                if let [x, y] = operands.as_slice() {
                    if operation.operator == "TD" {
                        leading = -number(y);
                    }
                    next_line(&mut line, number(x), number(y));
                }
            }
            "TL" => leading = operands.first().map_or(0.0, number),
            "T*" | "'" | "\"" => next_line(&mut line, 0.0, -leading),
            _ => {}
        }
        match operation.operator.as_str() {
            "BT" | "Tm" | "Td" | "TD" | "T*" | "'" | "\"" => follows = false,
            _ => {}
        }
        if !matches!(operation.operator.as_str(), "Tj" | "TJ" | "'" | "\"") {
            continue;
        }
        let mut text = String::new();
        let mut add = |object: &Object| {
            if let Object::String(bytes, _) = object {
                text.extend(bytes.iter().map(|byte| win_ansi(*byte)));
            }
        };
        match operands.last() {
            Some(Object::Array(parts)) => parts.iter().for_each(&mut add),
            Some(last) => add(last),
            None => {}
        }
        match found.last_mut() {
            Some(last) if follows => last.2.push_str(&text),
            _ => {
                let [.., x, y] = then(line, ground);
                found.push((x, y, text));
            }
        }
        follows = true;
    }
    found
}

/// The lines of the pages of a PDF, from the top of the first to the bottom of the last.
pub fn rows(bytes: &[u8]) -> Result<Vec<Row>, AppError> {
    let document = Document::load_mem(bytes).map_err(|_| unreadable())?;
    let mut rows = Vec::new();
    for (page, id) in document.get_pages() {
        // A font of several bytes a character would be read as nonsense.
        let fonts = document.get_page_fonts(id).map_err(|_| unreadable())?;
        if fonts.values().any(|font| {
            font.get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|kind| kind == b"Type0")
        }) {
            return Err(unreadable());
        }
        let content = document.get_page_content(id).map_err(|_| unreadable())?;
        let content = Content::decode(&content).map_err(|_| unreadable())?;
        let mut strings = strings(&content);
        strings.retain(|(_, _, text)| !text.trim().is_empty());
        strings.sort_by(|a, b| b.1.total_cmp(&a.1));
        let first = rows.len();
        for (x, y, text) in strings {
            let cell = Cell {
                x,
                text: text.trim().to_string(),
            };
            match rows[first..].last_mut() {
                Some(Row { y: last, cells, .. }) if (*last - y).abs() <= SAME_LINE => {
                    cells.push(cell)
                }
                _ => rows.push(Row {
                    page,
                    y,
                    cells: vec![cell],
                }),
            }
        }
        for row in &mut rows[first..] {
            row.cells.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
    }
    Ok(rows)
}
