//! The market radar (PLAN-5 § 5.4): the public series, how their documents are read, and the
//! measures taken on them. No network here.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

pub const TREASURY: &str = "TREASURY";
pub const ECB: &str = "ECB";

/// Weeks of the sensitivity, and the fewest pairs that make one.
pub const SENSITIVITY_WEEKS: usize = 52;
pub const MIN_PAIRS: usize = 40;
const SHORT_WEEKS: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Frequency {
    Daily,
    Monthly,
}

impl Frequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "DAILY",
            Self::Monthly => "MONTHLY",
        }
    }

    /// Civil days after the period before a figure is called old.
    pub fn stale_days(self) -> i64 {
        match self {
            Self::Daily => 5,
            Self::Monthly => 45,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Unit {
    /// A yield in percent; its moves are in basis points.
    Percent,
    /// Dollars for one euro; its moves are relative.
    UsdPerEur,
}

#[derive(Debug, Clone, Copy)]
pub struct Series {
    pub id: &'static str,
    /// The name of the column or of the key in the document of the source.
    pub tag: &'static str,
    pub source: &'static str,
    pub dataset: &'static str,
    pub label: &'static str,
    pub unit: Unit,
    pub frequency: Frequency,
    /// Maturity in years, for the yield curve.
    pub years: Option<f64>,
}

const fn treasury(id: &'static str, tag: &'static str, label: &'static str, years: f64) -> Series {
    Series {
        id,
        tag,
        source: TREASURY,
        dataset: "yield_curve",
        label,
        unit: Unit::Percent,
        frequency: Frequency::Daily,
        years: Some(years),
    }
}

const fn long_rate(id: &'static str, tag: &'static str, label: &'static str) -> Series {
    Series {
        id,
        tag,
        source: ECB,
        dataset: "long_rates",
        label,
        unit: Unit::Percent,
        frequency: Frequency::Monthly,
        years: None,
    }
}

pub const SERIES: &[Series] = &[
    treasury("US_1M", "BC_1MONTH", "US 1 mois", 1.0 / 12.0),
    treasury("US_2M", "BC_2MONTH", "US 2 mois", 2.0 / 12.0),
    treasury("US_3M", "BC_3MONTH", "US 3 mois", 0.25),
    treasury("US_4M", "BC_4MONTH", "US 4 mois", 4.0 / 12.0),
    treasury("US_6M", "BC_6MONTH", "US 6 mois", 0.5),
    treasury("US_1Y", "BC_1YEAR", "US 1 an", 1.0),
    treasury("US_2Y", "BC_2YEAR", "US 2 ans", 2.0),
    treasury("US_3Y", "BC_3YEAR", "US 3 ans", 3.0),
    treasury("US_5Y", "BC_5YEAR", "US 5 ans", 5.0),
    treasury("US_7Y", "BC_7YEAR", "US 7 ans", 7.0),
    treasury("US_10Y", "BC_10YEAR", "US 10 ans", 10.0),
    treasury("US_20Y", "BC_20YEAR", "US 20 ans", 20.0),
    treasury("US_30Y", "BC_30YEAR", "US 30 ans", 30.0),
    Series {
        id: "EURUSD",
        tag: "EXR.D.USD.EUR.SP00.A",
        source: ECB,
        dataset: "eurusd",
        label: "EUR/USD · dollars pour 1 euro",
        unit: Unit::UsdPerEur,
        frequency: Frequency::Daily,
        years: None,
    },
    long_rate(
        "FR10Y",
        "IRS.M.FR.L.L40.CI.0000.EUR.N.Z",
        "France · 10 ans · mensuel",
    ),
    long_rate(
        "DE10Y",
        "IRS.M.DE.L.L40.CI.0000.EUR.N.Z",
        "Allemagne · 10 ans · mensuel",
    ),
];

pub fn series(id: &str) -> Option<&'static Series> {
    SERIES.iter().find(|series| series.id == id)
}

/// One figure of a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub series: &'static str,
    /// `YYYY-MM-DD`, or `YYYY-MM` for a monthly series.
    pub period: String,
    pub value: f64,
    pub status: Option<String>,
}

fn plausible(unit: Unit, value: f64) -> bool {
    match unit {
        Unit::Percent => (-10.0..=50.0).contains(&value),
        Unit::UsdPerEur => (0.1..=10.0).contains(&value),
    }
}

fn observation(
    series: &'static Series,
    period: String,
    text: &str,
    status: Option<String>,
) -> Result<Observation, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("{} : valeur illisible", series.label))?;
    if !plausible(series.unit, value) {
        return Err(format!("{} : valeur hors bornes", series.label));
    }
    Ok(Observation {
        series: series.id,
        period,
        value,
        status,
    })
}

/// One day of the feed: its date, then its columns as written.
type Entry = (Option<NaiveDate>, Vec<(&'static Series, String)>);

/// The daily yield curve of the US Treasury (Atom). Columns are read by name; the whole
/// document is refused when it is not one, or is cut short.
pub fn parse_treasury(body: &str) -> Result<Vec<Observation>, String> {
    let mut reader = Reader::from_str(body);
    let (mut opened, mut closed) = (false, false);
    let mut found = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut field = String::new();
    loop {
        match reader
            .read_event()
            .map_err(|_| "document illisible".to_string())?
        {
            Event::Start(start) => match start.local_name().as_ref() {
                "feed" => opened = true,
                "properties" => entry = Some((None, Vec::new())),
                name => field = name.to_owned(),
            },
            Event::End(end) => {
                match end.local_name().as_ref() {
                    "feed" => closed = true,
                    "properties" => {
                        if let Some((day, values)) = entry.take() {
                            let day = day.ok_or("observation sans date")?;
                            for (series, text) in values {
                                found.push(observation(series, day.to_string(), &text, None)?);
                            }
                        }
                    }
                    _ => {}
                }
                field.clear();
            }
            Event::Text(text) => {
                let Some((day, values)) = entry.as_mut() else {
                    continue;
                };
                let text = text.xml10_content();
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                if field == "NEW_DATE" {
                    // A date of New York: it is kept as written, never turned into an instant.
                    *day = text.get(..10).and_then(|day| day.parse().ok());
                } else if let Some(series) = SERIES
                    .iter()
                    .find(|series| series.source == TREASURY && series.tag == field)
                {
                    values.push((series, text.to_owned()));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !(opened && closed) {
        return Err("ce n'est pas le flux attendu, ou il est tronqué".into());
    }
    Ok(found)
}

/// The CSV of the ECB data portal, columns read by name.
pub fn parse_ecb(body: &str) -> Result<Vec<Observation>, String> {
    let mut reader = csv::Reader::from_reader(body.as_bytes());
    let headers = reader.headers().map_err(|_| "document illisible")?.clone();
    let column = |name: &str| headers.iter().position(|header| header == name);
    let (Some(key), Some(period), Some(value)) =
        (column("KEY"), column("TIME_PERIOD"), column("OBS_VALUE"))
    else {
        return Err("ce n'est pas le flux attendu".into());
    };
    let status = column("OBS_STATUS");
    let mut found = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| "document tronqué ou illisible")?;
        let Some(series) = SERIES
            .iter()
            .find(|series| series.source == ECB && Some(series.tag) == record.get(key))
        else {
            continue;
        };
        let period = record.get(period).unwrap_or_default();
        if period_end(period, series.frequency).is_none() {
            return Err(format!("{} : période illisible", series.label));
        }
        let text = record.get(value).unwrap_or_default();
        if text.trim().is_empty() {
            continue;
        }
        let status = status
            .and_then(|column| record.get(column))
            .map(str::to_owned);
        found.push(observation(series, period.to_owned(), text, status)?);
    }
    Ok(found)
}

/// The last day a period speaks of.
pub fn period_end(period: &str, frequency: Frequency) -> Option<NaiveDate> {
    match frequency {
        Frequency::Daily => period.parse().ok(),
        Frequency::Monthly => {
            let (year, month) = period.split_once('-')?;
            let (year, month): (i32, u32) = (year.parse().ok()?, month.parse().ok()?);
            let next = if month == 12 {
                NaiveDate::from_ymd_opt(year + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1)
            };
            NaiveDate::from_ymd_opt(year, month, 1)?;
            next?.pred_opt()
        }
    }
}

/// The series of one figure, by period.
pub type Points = BTreeMap<String, f64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Range {
    #[serde(rename = "1m")]
    Month,
    #[serde(rename = "3m")]
    Quarter,
    #[serde(rename = "1y")]
    Year,
}

impl Range {
    pub fn days(self) -> u64 {
        match self {
            Self::Month => 30,
            Self::Quarter => 91,
            Self::Year => 365,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub period: String,
    pub value: f64,
    /// Something is missing before this point: no line is drawn to it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Basis points for a yield, percent for an exchange rate.
    pub value: f64,
    pub basis_points: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub last: Point,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    pub stale: bool,
    pub points: Vec<Point>,
}

/// Whether something is missing between two periods that follow each other.
fn gap(before: NaiveDate, after: NaiveDate, frequency: Frequency) -> bool {
    match frequency {
        Frequency::Daily => (after - before).num_days() > 7,
        Frequency::Monthly => {
            let months = |day: NaiveDate| day.year() * 12 + day.month() as i32;
            months(after) - months(before) > 1
        }
    }
}

/// The last value, its move over `range`, and the points of the curve.
pub fn read(
    definition: &Series,
    points: &Points,
    range: Range,
    today: NaiveDate,
    stale_days: i64,
) -> Option<Reading> {
    let frequency = definition.frequency;
    let dated: Vec<(NaiveDate, &String, f64)> = points
        .iter()
        .filter_map(|(period, value)| Some((period_end(period, frequency)?, period, *value)))
        .filter(|(day, ..)| frequency == Frequency::Monthly || *day <= today)
        .collect();
    let &(last_day, last_period, last_value) = dated.last()?;
    let target = last_day.checked_sub_days(Days::new(range.days()))?;
    // The last figure known at the date looked for, never one of after.
    let reference = dated
        .iter()
        .rev()
        .find(|(day, ..)| *day <= target)
        .filter(|(day, ..)| !gap(*day, target, frequency));
    let point = |period: &String, value: f64, gap: bool| Point {
        period: period.clone(),
        value,
        gap,
    };
    let from = reference.map_or(target, |(day, ..)| *day);
    let mut before: Option<NaiveDate> = None;
    let drawn = dated
        .iter()
        .filter(|(day, ..)| *day >= from)
        .map(|&(day, period, value)| {
            let missing = before.is_some_and(|before| gap(before, day, frequency));
            before = Some(day);
            point(period, value, missing)
        })
        .collect();
    let change = reference.map(|&(_, _, value)| match definition.unit {
        Unit::Percent => Change {
            value: (last_value - value) * 100.0,
            basis_points: true,
        },
        Unit::UsdPerEur => Change {
            value: (last_value / value - 1.0) * 100.0,
            basis_points: false,
        },
    });
    Some(Reading {
        last: point(last_period, last_value, false),
        reference: reference.map(|&(_, period, value)| point(period, value, false)),
        change,
        stale: (today - last_day).num_days() > stale_days,
        points: drawn,
    })
}

/// A difference of two yields at the same date, in basis points.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spread {
    pub period: String,
    pub bp: f64,
    /// The same difference at each period the two have.
    pub points: Vec<Point>,
}

/// `first` less `second`, on their common periods only.
pub fn spread(first: &Points, second: &Points) -> Option<Spread> {
    let points: Vec<Point> = first
        .iter()
        .filter_map(|(period, value)| {
            Some(Point {
                period: period.clone(),
                value: (value - second.get(period)?) * 100.0,
                gap: false,
            })
        })
        .collect();
    let last = points.last()?;
    Some(Spread {
        period: last.period.clone(),
        bp: last.value,
        points,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurvePoint {
    pub label: &'static str,
    pub years: f64,
    pub value: f64,
}

/// The yield curve of one date: only the maturities known that day, none interpolated.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Curve {
    pub day: String,
    pub points: Vec<CurvePoint>,
}

/// The curve of the last day at or before `limit`.
pub fn curve(all: &BTreeMap<&'static str, Points>, limit: NaiveDate) -> Option<Curve> {
    let maturities = || SERIES.iter().filter(|series| series.years.is_some());
    let limit = limit.to_string();
    let day = maturities()
        .filter_map(|series| all.get(series.id)?.range(..=limit.clone()).next_back())
        .map(|(day, _)| day.clone())
        .max()?;
    let points: Vec<CurvePoint> = maturities()
        .filter_map(|series| {
            Some(CurvePoint {
                label: series.label,
                years: series.years?,
                value: *all.get(series.id)?.get(&day)?,
            })
        })
        .collect();
    Some(Curve { day, points })
}

/// How the weeks of the portfolio went with the weeks of a yield. Descriptive only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sensitivity {
    /// Points of return for +100 basis points.
    pub slope: f64,
    pub correlation: f64,
    pub pairs: usize,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The same slope on the last half of the window, when it can be taken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_slope: Option<f64>,
    /// The two windows do not even agree on the sense.
    pub unstable: bool,
}

/// The last day of each week, with its value.
fn weekly<T: Copy>(
    values: impl Iterator<Item = (NaiveDate, T)>,
) -> BTreeMap<(i32, u32), (NaiveDate, Vec<T>)> {
    let mut weeks: BTreeMap<(i32, u32), (NaiveDate, Vec<T>)> = BTreeMap::new();
    for (day, value) in values {
        let week = day.iso_week();
        let slot = weeks
            .entry((week.year(), week.week()))
            .or_insert((day, Vec::new()));
        slot.0 = day;
        slot.1.push(value);
    }
    weeks
}

fn regression(pairs: &[(f64, f64)]) -> Option<(f64, f64)> {
    let count = pairs.len() as f64;
    let mean_x = pairs.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = pairs.iter().map(|(_, y)| y).sum::<f64>() / count;
    let sum = |term: &dyn Fn(f64, f64) -> f64| {
        pairs
            .iter()
            .map(|&(x, y)| term(x - mean_x, y - mean_y))
            .sum::<f64>()
    };
    let (xx, yy, xy) = (sum(&|x, _| x * x), sum(&|_, y| y * y), sum(&|x, y| x * y));
    (xx > 1e-12 && yy > 1e-12).then(|| (xy / xx, xy / (xx * yy).sqrt()))
}

/// `returns` are daily, corrected for what came in or out (0.01 for 1 %); `yields` are in
/// percent. The week of `today` is left out: it is not over. `Err` says how many pairs there
/// were when there are too few.
pub fn sensitivity(
    returns: &[(NaiveDate, f64)],
    yields: &Points,
    today: NaiveDate,
) -> Result<Sensitivity, usize> {
    let this_week = (today.iso_week().year(), today.iso_week().week());
    let portfolio = weekly(returns.iter().copied());
    let rates = weekly(
        yields
            .iter()
            .filter_map(|(period, value)| Some((period.parse().ok()?, *value))),
    );
    let mut pairs: Vec<(NaiveDate, f64, f64)> = Vec::new();
    for (week, (day, values)) in &portfolio {
        if *week >= this_week {
            continue;
        }
        let Some((_, rate)) = rates.get(week) else {
            continue;
        };
        // The week before, in the series of the yield.
        let Some((_, (before_day, before))) = rates.range(..week).next_back() else {
            continue;
        };
        if (*day - *before_day).num_days() > 14 {
            continue;
        }
        let (Some(rate), Some(before)) = (rate.last(), before.last()) else {
            continue;
        };
        let weekly_return = values
            .iter()
            .fold(1.0, |total, value| total * (1.0 + value))
            - 1.0;
        // Percentage points of yield against percent of return: the slope is per 100 bp.
        pairs.push((*day, rate - before, weekly_return * 100.0));
    }
    let window = &pairs[pairs.len().saturating_sub(SENSITIVITY_WEEKS)..];
    let count = window.len();
    if count < MIN_PAIRS {
        return Err(count);
    }
    let values =
        |of: &[(NaiveDate, f64, f64)]| of.iter().map(|&(_, x, y)| (x, y)).collect::<Vec<_>>();
    let (slope, correlation) = regression(&values(window)).ok_or(count)?;
    let recent_slope = regression(&values(&window[count - SHORT_WEEKS..])).map(|(slope, _)| slope);
    Ok(Sensitivity {
        slope,
        correlation,
        pairs: count,
        from: window[0].0,
        to: window[count - 1].0,
        unstable: recent_slope.is_some_and(|recent| recent * slope < 0.0),
        recent_slope,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn points(values: &[(&str, f64)]) -> Points {
        values
            .iter()
            .map(|(period, value)| (period.to_string(), *value))
            .collect()
    }

    /// A made-up feed in the shape of the Treasury one, with a column it did not have.
    const TREASURY_FEED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns:d="urn:d" xmlns:m="urn:m" xmlns="http://www.w3.org/2005/Atom">
<title type="text">DailyTreasuryYieldCurveRateData</title>
<entry><content type="application/xml"><m:properties>
<d:NEW_DATE m:type="Edm.DateTime">2026-01-02T00:00:00</d:NEW_DATE>
<d:BC_1MONTH m:null="true" />
<d:BC_1_5MONTH m:type="Edm.Double">3.71</d:BC_1_5MONTH>
<d:BC_2YEAR m:type="Edm.Double">3.47</d:BC_2YEAR>
<d:BC_10YEAR m:type="Edm.Double">4.19</d:BC_10YEAR>
</m:properties></content></entry>
</feed>"#;

    #[test]
    fn reads_the_yield_curve_and_its_slope() {
        let found = parse_treasury(TREASURY_FEED).unwrap();
        assert_eq!(found.len(), 2, "a missing maturity and an unknown one");
        let mut all: BTreeMap<&'static str, Points> = BTreeMap::new();
        for one in &found {
            all.entry(one.series)
                .or_default()
                .insert(one.period.clone(), one.value);
        }
        let slope = spread(&all["US_10Y"], &all["US_2Y"]).unwrap();
        assert!((slope.bp - 72.0).abs() < 1e-9);
        let seen = curve(&all, day("2026-12-14")).unwrap();
        assert_eq!((seen.day.as_str(), seen.points.len()), ("2026-01-02", 2));
        assert!(curve(&all, day("2026-01-01")).is_none());
    }

    #[test]
    fn refuses_a_page_or_a_cut_document_whole() {
        assert!(parse_treasury("<html><body>Maintenance</body></html>").is_err());
        assert!(parse_treasury(&TREASURY_FEED[..TREASURY_FEED.len() - 120]).is_err());
        assert!(parse_ecb("<html><body>Maintenance</body></html>").is_err());
        let cut = "KEY,TIME_PERIOD,OBS_VALUE,OBS_STATUS\nEXR.D.USD.EUR.SP00.A,2026-11-02,1.12,A\nEXR.D.USD";
        assert!(parse_ecb(cut).is_err());
        let absurd = "KEY,TIME_PERIOD,OBS_VALUE\nEXR.D.USD.EUR.SP00.A,2026-11-02,1120\n";
        assert!(parse_ecb(absurd).is_err());
    }

    #[test]
    fn reads_the_ecb_columns_by_name_and_keeps_the_frequencies_apart() {
        let body = "OBS_STATUS,EXTRA,OBS_VALUE,TIME_PERIOD,KEY,TITLE\n\
            A,x,1.1216,2026-11-02,EXR.D.USD.EUR.SP00.A,\"rate, one\"\n\
            A,x,,2026-11-03,EXR.D.USD.EUR.SP00.A,holiday\n\
            A,x,3.45,2026-10,IRS.M.FR.L.L40.CI.0000.EUR.N.Z,t\n\
            A,x,2.70,2026-10,IRS.M.DE.L.L40.CI.0000.EUR.N.Z,t\n\
            A,x,3.60,2026-11,IRS.M.FR.L.L40.CI.0000.EUR.N.Z,t\n";
        let found = parse_ecb(body).unwrap();
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].series, "EURUSD");
        assert_eq!(series("EURUSD").unwrap().frequency, Frequency::Daily);
        assert_eq!(series("FR10Y").unwrap().frequency, Frequency::Monthly);
        // Germany has no November yet: the gap is the one of October.
        let fr = points(&[("2026-10", 3.45), ("2026-11", 3.60)]);
        let de = points(&[("2026-10", 2.70)]);
        let gap = spread(&fr, &de).unwrap();
        assert_eq!(gap.period, "2026-10");
        assert!((gap.bp - 75.0).abs() < 1e-9);
    }

    #[test]
    fn measures_the_move_from_the_last_figure_known_then() {
        let ten = series("US_10Y").unwrap();
        // Over a year change and a holiday Monday.
        let known = points(&[
            ("2026-12-01", 4.00),
            ("2026-12-31", 4.10),
            ("2027-01-04", 4.20),
            ("2027-02-02", 4.35),
        ]);
        let month = read(ten, &known, Range::Month, day("2027-02-03"), 5).unwrap();
        assert_eq!(month.reference.as_ref().unwrap().period, "2026-12-31");
        assert!((month.change.unwrap().value - 25.0).abs() < 1e-9);
        assert!(month.change.unwrap().basis_points && !month.stale);
        assert!(month.points.last().unwrap().gap, "a month without a figure");
        let old = read(ten, &known, Range::Month, day("2027-02-09"), 5).unwrap();
        assert!(old.stale);
        // Nothing near the date looked for: no move rather than a wrong one.
        let holes = points(&[("2026-10-01", 4.0), ("2027-02-02", 4.3)]);
        assert!(read(ten, &holes, Range::Month, day("2027-02-03"), 5)
            .unwrap()
            .change
            .is_none());
        let rate = series("EURUSD").unwrap();
        let fx = points(&[("2027-01-01", 1.10), ("2027-01-31", 1.155)]);
        let seen = read(rate, &fx, Range::Month, day("2027-02-01"), 5).unwrap();
        assert!((seen.change.unwrap().value - 5.0).abs() < 1e-9);
        assert!(!seen.change.unwrap().basis_points);
    }

    #[test]
    fn dates_a_monthly_figure_at_the_end_of_its_month() {
        let fr = series("FR10Y").unwrap();
        assert_eq!(
            period_end("2026-02", Frequency::Monthly),
            Some(day("2026-02-28"))
        );
        assert_eq!(
            period_end("2026-12", Frequency::Monthly),
            Some(day("2026-12-31"))
        );
        assert_eq!(period_end("2026-13", Frequency::Monthly), None);
        let known = points(&[("2026-09", 3.3), ("2026-10", 3.45)]);
        let seen = read(fr, &known, Range::Month, day("2026-12-10"), 45).unwrap();
        assert!(!seen.stale);
        assert_eq!(seen.reference.unwrap().period, "2026-09");
        assert!(
            read(fr, &known, Range::Month, day("2026-12-20"), 45)
                .unwrap()
                .stale
        );
    }

    /// Sixty weeks where the portfolio moves by `slope` points for +100 bp.
    fn weeks(count: u64, slope: impl Fn(u64) -> f64) -> (Vec<(NaiveDate, f64)>, Points) {
        let start = day("2025-06-06");
        let mut rate = 4.0;
        let mut returns = Vec::new();
        let mut yields = Points::new();
        yields.insert(start.to_string(), rate);
        for week in 1..=count {
            let friday = start + Days::new(7 * week);
            let change = [0.10, -0.05, 0.02, -0.08, 0.04][(week % 5) as usize];
            rate += change;
            yields.insert(friday.to_string(), rate);
            returns.push((friday, slope(week) * change / 100.0));
        }
        (returns, yields)
    }

    #[test]
    fn finds_a_known_sensitivity_and_says_when_it_turns() {
        let (returns, yields) = weeks(60, |_| -3.0);
        let found = sensitivity(&returns, &yields, day("2026-12-14")).unwrap();
        assert_eq!(found.pairs, 52);
        assert!((found.slope + 3.0).abs() < 1e-9 && (found.correlation + 1.0).abs() < 1e-9);
        assert!(!found.unstable);
        let (returns, yields) = weeks(60, |week| if week > 34 { 1.0 } else { -6.0 });
        let turned = sensitivity(&returns, &yields, day("2026-12-14")).unwrap();
        assert!(turned.slope < 0.0 && turned.recent_slope.unwrap() > 0.0 && turned.unstable);
        let (returns, yields) = weeks(20, |_| 1.0);
        assert_eq!(sensitivity(&returns, &yields, day("2026-12-14")), Err(20));
        // A yield that never moves explains nothing.
        let (returns, _) = weeks(60, |_| 1.0);
        let flat = returns
            .iter()
            .map(|(day, _)| (day.to_string(), 4.0))
            .collect();
        assert!(sensitivity(&returns, &flat, day("2026-12-14")).is_err());
    }
}
