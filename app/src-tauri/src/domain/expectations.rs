//! What the market expected and what was published (PLAN-5 § 5.1): the observations taken
//! from an answer of Yahoo or from a file, without any reading or writing.

use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::domain::bilan::paris_day;
use crate::domain::earnings;

/// How long the period of a figure is: two lengths are never compared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PeriodKind {
    #[default]
    Quarter,
    Half,
    Year,
}

impl PeriodKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quarter => "QUARTER",
            Self::Half => "HALF",
            Self::Year => "YEAR",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "" | "QUARTER" => Some(Self::Quarter),
            "HALF" => Some(Self::Half),
            "YEAR" => Some(Self::Year),
            _ => None,
        }
    }
}

/// The accounting base of a figure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    Adjusted,
    Gaap,
    #[default]
    Unknown,
}

impl Basis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adjusted => "adjusted",
            Self::Gaap => "gaap",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | "unknown" => Some(Self::Unknown),
            "adjusted" => Some(Self::Adjusted),
            "gaap" => Some(Self::Gaap),
            _ => None,
        }
    }
}

/// Where a figure comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Origin {
    /// Received by Vigie from a service.
    Feed,
    /// Typed by the user.
    Manual,
    /// Read from a file, with the dates the file declares.
    Import,
    /// The user's own estimate, never a consensus.
    Personal,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Feed => "FEED",
            Self::Manual => "MANUAL",
            Self::Import => "IMPORT",
            Self::Personal => "PERSONAL",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "FEED" => Self::Feed,
            "IMPORT" => Self::Import,
            "PERSONAL" => Self::Personal,
            _ => Self::Manual,
        }
    }
}

/// When a figure was known. `declared_*` comes from a file and wins over `observed_at`,
/// which is then only the instant of the import.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub observed_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared_day: Option<NaiveDate>,
}

impl Stamp {
    pub fn seen(observed_at: i64) -> Self {
        Self {
            observed_at,
            ..Default::default()
        }
    }

    /// The Paris day the figure was known.
    pub fn day(&self) -> Option<NaiveDate> {
        self.declared_day
            .or_else(|| paris_day(self.declared_at.unwrap_or(self.observed_at)))
    }

    /// The instant the figure was known; `None` when only the day is.
    pub fn instant(&self) -> Option<i64> {
        match (self.declared_at, self.declared_day) {
            (Some(at), _) => Some(at),
            (None, Some(_)) => None,
            (None, None) => Some(self.observed_at),
        }
    }

    /// Orders observations: the day first, then the instant.
    pub fn order(&self) -> (Option<NaiveDate>, i64) {
        (self.day(), self.instant().unwrap_or(0))
    }
}

/// What was expected of a period, at a moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    pub source: String,
    pub symbol: String,
    pub period_end: NaiveDate,
    pub period_kind: PeriodKind,
    pub event_day: Option<NaiveDate>,
    pub date_is_estimate: Option<bool>,
    #[serde(flatten)]
    pub stamp: Stamp,
    pub published_at: Option<i64>,
    pub currency: Option<String>,
    pub basis: Basis,
    pub eps: Option<f64>,
    pub revenue: Option<f64>,
    pub origin: Origin,
}

/// What was published of a period, or published again.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reported {
    pub source: String,
    pub symbol: String,
    pub period_end: NaiveDate,
    pub period_kind: PeriodKind,
    pub effective_day: Option<NaiveDate>,
    #[serde(flatten)]
    pub stamp: Stamp,
    pub published_at: Option<i64>,
    pub currency: Option<String>,
    pub basis: Basis,
    pub eps: Option<f64>,
    pub revenue: Option<f64>,
    pub eps_estimate_history: Option<f64>,
    pub revenue_estimate_history: Option<f64>,
    pub gross_margin: Option<f64>,
    pub operating_margin: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub url: Option<String>,
    pub origin: Origin,
}

fn hashed(parts: &[String]) -> String {
    let digest = Sha256::digest(parts.join("\u{1f}").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn written<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

impl Estimate {
    /// What makes two observations the same figure.
    pub fn hash(&self) -> String {
        hashed(&[
            written(self.event_day),
            written(self.date_is_estimate),
            written(self.currency.as_ref()),
            self.basis.as_str().into(),
            written(self.eps),
            written(self.revenue),
            self.period_kind.as_str().into(),
        ])
    }
}

impl Reported {
    pub fn hash(&self) -> String {
        hashed(&[
            written(self.effective_day),
            written(self.currency.as_ref()),
            self.basis.as_str().into(),
            written(self.eps),
            written(self.revenue),
            written(self.eps_estimate_history),
            written(self.revenue_estimate_history),
            written(self.gross_margin),
            written(self.operating_margin),
            written(self.free_cash_flow),
            self.period_kind.as_str().into(),
        ])
    }
}

/// What an answer of Yahoo tells, seen at `now`. Nothing from an empty or refused one.
pub fn from_answer(
    isin: &str,
    symbol: &str,
    json: &str,
    now: i64,
) -> (Vec<Estimate>, Vec<Reported>) {
    let _ = isin;
    let figures = earnings::figures(json);
    let today = paris_day(now);
    let reported: Vec<Reported> = figures
        .quarters
        .iter()
        .filter(|quarter| quarter.eps.is_some() || quarter.revenue.is_some())
        .map(|quarter| Reported {
            source: "YAHOO".into(),
            symbol: symbol.into(),
            period_end: quarter.period_end,
            period_kind: PeriodKind::Quarter,
            effective_day: quarter.reported,
            stamp: Stamp::seen(now),
            published_at: None,
            currency: quarter.currency.clone(),
            basis: Basis::Unknown,
            eps: quarter.eps,
            revenue: quarter.revenue,
            eps_estimate_history: quarter.eps_estimate,
            revenue_estimate_history: None,
            gross_margin: None,
            operating_margin: None,
            free_cash_flow: None,
            url: None,
            origin: Origin::Feed,
        })
        .collect();
    let estimates = figures
        .next
        .into_iter()
        // A calendar that is late still speaks of what has just been published.
        .filter(|next| today.is_some_and(|today| next.day >= today))
        .filter_map(|next| {
            let period_end = next.period_end?;
            let known = reported.iter().any(|line| line.period_end == period_end);
            (!known && (next.eps_estimate.is_some() || next.revenue_estimate.is_some())).then(
                || Estimate {
                    source: "YAHOO".into(),
                    symbol: symbol.into(),
                    period_end,
                    period_kind: PeriodKind::Quarter,
                    event_day: Some(next.day),
                    date_is_estimate: next.date_is_estimate,
                    stamp: Stamp::seen(now),
                    published_at: None,
                    currency: next.currency,
                    basis: Basis::Unknown,
                    eps: next.eps_estimate,
                    revenue: next.revenue_estimate,
                    origin: Origin::Feed,
                },
            )
        })
        .collect();
    (estimates, reported)
}

/// A line of the file of Vigie, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Estimate(String, Estimate),
    Reported(String, Reported),
}

pub const IMPORT_HEADER: &str =
    "isin;symbol;period_end;event_day;observed_at;kind;currency;basis;eps;revenue;source";
const COLUMNS: usize = 11;

fn isin_of(text: &str) -> Result<String, String> {
    let isin = text.trim().to_ascii_uppercase();
    let shaped = isin.len() == 12
        && isin.chars().all(|c| c.is_ascii_alphanumeric())
        && isin.chars().take(2).all(|c| c.is_ascii_alphabetic());
    shaped
        .then_some(isin)
        .ok_or_else(|| "ISIN incorrect".into())
}

fn day_of(text: &str, name: &str) -> Result<NaiveDate, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{name} : date attendue au format AAAA-MM-JJ"))
}

/// A finite number with a point for decimals; nothing for an empty cell.
fn number_of(text: &str, name: &str) -> Result<Option<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && value.abs() < 1e16)
        .map(Some)
        .ok_or_else(|| format!("{name} : nombre incorrect (décimales au point)"))
}

fn line_of(cells: &[&str], now: i64) -> Result<Line, String> {
    let isin = isin_of(cells[0])?;
    let symbol = cells[1].trim().to_owned();
    let period_end = day_of(cells[2], "period_end")?;
    let event_day = match cells[3].trim() {
        "" => None,
        text => Some(day_of(text, "event_day")?),
    };
    let declared = cells[4].trim();
    let (declared_at, declared_day) = match DateTime::parse_from_rfc3339(declared) {
        Ok(instant) => (Some(instant.timestamp()), None),
        Err(_) => (None, Some(day_of(declared, "observed_at")?)),
    };
    let stamp = Stamp {
        observed_at: now,
        declared_at,
        declared_day,
    };
    if stamp.instant().is_some_and(|at| at > now + 86_400) || stamp.day() > paris_day(now + 86_400)
    {
        return Err("observed_at : date dans le futur".into());
    }
    let currency = match cells[6].trim().to_ascii_uppercase() {
        text if text.is_empty() => None,
        text if text.len() == 3 && text.chars().all(|c| c.is_ascii_alphabetic()) => Some(text),
        _ => return Err("currency : code de devise à trois lettres".into()),
    };
    let basis = Basis::parse(cells[7]).ok_or("basis : adjusted, gaap ou unknown")?;
    let eps = number_of(cells[8], "eps")?;
    let revenue = number_of(cells[9], "revenue")?;
    if eps.is_none() && revenue.is_none() {
        return Err("ni eps ni revenue".into());
    }
    if eps.is_some_and(|eps| eps.abs() >= 1e9) {
        return Err("eps : hors limites".into());
    }
    let source = match cells[10].trim() {
        "" => return Err("source manquante".into()),
        text => text.to_owned(),
    };
    match cells[5].trim().to_ascii_lowercase().as_str() {
        kind @ ("estimate" | "personal") => Ok(Line::Estimate(
            isin,
            Estimate {
                source,
                symbol,
                period_end,
                period_kind: PeriodKind::Quarter,
                event_day,
                date_is_estimate: None,
                stamp,
                published_at: None,
                currency,
                basis,
                eps,
                revenue,
                origin: if kind == "personal" {
                    Origin::Personal
                } else {
                    Origin::Import
                },
            },
        )),
        "actual" => Ok(Line::Reported(
            isin,
            Reported {
                source,
                symbol,
                period_end,
                period_kind: PeriodKind::Quarter,
                effective_day: event_day,
                stamp,
                published_at: None,
                currency,
                basis,
                eps,
                revenue,
                eps_estimate_history: None,
                revenue_estimate_history: None,
                gross_margin: None,
                operating_margin: None,
                free_cash_flow: None,
                url: None,
                origin: Origin::Import,
            },
        )),
        _ => Err("kind : estimate, actual ou personal".into()),
    }
}

/// The lines of a file with their number, or why each is refused.
pub type Imported = Vec<(usize, Result<Line, String>)>;

/// Reads the file of Vigie: each line with its number in the file, or why it is refused.
/// The header is required and nothing is read without it.
pub fn read_import(text: &str, now: i64) -> Result<Imported, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut records = reader.records();
    let header = records
        .next()
        .and_then(Result::ok)
        .map(|record| record.iter().map(str::trim).collect::<Vec<_>>().join(";"));
    if header.as_deref() != Some(IMPORT_HEADER) {
        return Err(format!("La première ligne doit être : {IMPORT_HEADER}"));
    }
    Ok(records
        .enumerate()
        .map(|(index, record)| {
            let number = index + 2;
            let line = match &record {
                Ok(record) if record.len() == COLUMNS => {
                    line_of(&record.iter().collect::<Vec<_>>(), now)
                }
                Ok(record) => Err(format!("{} colonnes au lieu de {COLUMNS}", record.len())),
                Err(_) => Err("ligne illisible".into()),
            };
            (number, line)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = include_str!("../../../docs/exemples/attentes-reponse-1.json");
    const AFTER: &str = include_str!("../../../docs/exemples/attentes-reponse-2.json");
    const FILE: &str = include_str!("../../../docs/exemples/attentes.csv");

    fn at(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    #[test]
    fn takes_the_expected_and_the_published_figures_of_an_answer() {
        let (estimates, reported) = from_answer("X", "DEMO", BEFORE, at("2026-10-20T12:00:00Z"));
        assert_eq!(estimates.len(), 1);
        assert_eq!(estimates[0].period_end.to_string(), "2026-09-30");
        assert_eq!(estimates[0].revenue, Some(1e9));
        assert_eq!(estimates[0].eps, Some(1.2));
        assert_eq!(estimates[0].date_is_estimate, Some(false));
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].eps_estimate_history, Some(1.0));

        let (estimates, reported) = from_answer("X", "DEMO", AFTER, at("2026-10-23T12:00:00Z"));
        assert_eq!(estimates[0].period_end.to_string(), "2026-12-31");
        assert_eq!(reported[0].eps, Some(1.32));
        // The expected revenue of a past quarter is not in the answer any more.
        assert_eq!(reported[0].revenue_estimate_history, None);
    }

    #[test]
    fn archives_nothing_from_an_empty_answer_or_a_calendar_that_is_late() {
        for json in ["{}", "<html>", r#"{"quoteSummary":{"result":[]}}"#] {
            let (estimates, reported) = from_answer("X", "DEMO", json, at("2026-10-20T12:00:00Z"));
            assert!(estimates.is_empty() && reported.is_empty(), "{json}");
        }
        // The calendar still announces a date that is over.
        let (estimates, _) = from_answer("X", "DEMO", BEFORE, at("2026-11-20T12:00:00Z"));
        assert!(estimates.is_empty());
    }

    #[test]
    fn reads_the_file_of_the_plan() {
        let lines = read_import(FILE, at("2026-12-14T12:00:00Z")).unwrap();
        assert_eq!(lines.len(), 2);
        let Ok(Line::Estimate(isin, estimate)) = &lines[0].1 else {
            panic!("an estimate");
        };
        assert_eq!(isin, "US0000000002");
        assert_eq!(estimate.stamp.declared_at, Some(at("2026-10-20T14:00:00Z")));
        assert_eq!(estimate.origin, Origin::Import);
        assert!(matches!(&lines[1].1, Ok(Line::Reported(_, r)) if r.eps == Some(1.32)));
    }

    #[test]
    fn says_which_line_is_wrong_and_why() {
        let now = at("2026-12-14T12:00:00Z");
        let file = format!(
            "\u{feff}{IMPORT_HEADER}\n\
             US0000000002;DEMO;2026-09-30;;2026-10-20;estimate;USD;adjusted;1,20;;demo\n\
             US0000000002;DEMO;30/09/2026;;2026-10-20;estimate;USD;adjusted;1.2;;demo\n\
             US0000000002;DEMO;2026-09-30;;2027-10-20;estimate;USD;adjusted;1.2;;demo\n\
             US0000000002;DEMO;2026-09-30;;2026-10-20;estimate;USD;adjusted;;;demo\n\
             US0000000002;DEMO;2026-09-30;;2026-10-20;estimate;USD;adjusted;NaN;;demo\n\
             US0000000002;DEMO;2026-09-30\n\
             US0000000002;DEMO;2026-09-30;;2026-10-20;estimate;USD;;-0.5;;demo\n"
        );
        let lines = read_import(&file, now).unwrap();
        let wrong: Vec<usize> = lines
            .iter()
            .filter(|(_, line)| line.is_err())
            .map(|(number, _)| *number)
            .collect();
        assert_eq!(wrong, [2, 3, 4, 5, 6, 7]);
        let Ok(Line::Estimate(_, last)) = &lines[6].1 else {
            panic!("an estimate");
        };
        // A day without an hour stays a day.
        assert_eq!(last.stamp.instant(), None);
        assert_eq!(last.stamp.day().unwrap().to_string(), "2026-10-20");
        assert!(read_import("isin;eps\n", now).is_err());
    }
}
