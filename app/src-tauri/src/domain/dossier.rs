//! The dossier of the results of a company (PLAN-5 § 5.1): for each period, what was
//! expected before the announcement, what was published, the gap and how the price moved.
//! Everything is computed from what is given; nothing is read or written here.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::domain::expectations::{Basis, Estimate, Origin, PeriodKind, Reported};

/// A date of Trade Republic this close to the one of the figure is the same announcement.
const MATCH_DAYS: i64 = 7;
/// Without any date for the figure, the announcement is sought this long after the period.
const PUBLICATION_DAYS: u64 = 135;
/// The revisions shown: what was expected so many days before.
const BACK: [u64; 3] = [7, 30, 90];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Metric {
    Eps,
    Revenue,
    GrossMargin,
    OperatingMargin,
}

impl Metric {
    pub fn is_margin(self) -> bool {
        matches!(self, Self::GrossMargin | Self::OperatingMargin)
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "eps" => Some(Self::Eps),
            "revenue" => Some(Self::Revenue),
            "gross_margin" => Some(Self::GrossMargin),
            "operating_margin" => Some(Self::OperatingMargin),
            _ => None,
        }
    }
}

/// Where an expected figure comes from, the most trusted first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Provenance {
    /// Seen by Vigie before the announcement.
    Observed,
    /// From a file, with the date it declares.
    Imported,
    /// Typed by the user as a consensus he read.
    Manual,
    /// Given afterwards by the service.
    History,
    /// The user's own estimate: shown, never used as what was expected.
    Personal,
    /// A published figure.
    Published,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    pub value: f64,
    pub provenance: Provenance,
    pub source: String,
    #[serde(skip)]
    pub symbol: String,
    pub basis: Basis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// Day it was known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub metric: Metric,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<Figure>,
    /// Expected figures that say something else.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<Figure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub restatements: Vec<Figure>,
    /// Published less expected; in points for a margin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surprise_pct: Option<f64>,
    /// Why there is no gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RevisionPoint {
    pub day: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenue: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Back {
    /// 7, 30 or 90 days before the reference.
    pub days: u64,
    /// The last figure known then, with its own date; absent without one that old.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<RevisionPoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Revisions {
    pub points: Vec<RevisionPoint>,
    pub back: Vec<Back>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub day: NaiveDate,
    pub pct: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparator_pct: Option<f64>,
    /// The move of the stock less the one of the comparator, in points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_points: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    /// Last finished close before the day of the announcement.
    pub before: NaiveDate,
    /// First finished close after it.
    pub first: Move,
    /// Fifth and twentieth sessions from the same base.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fifth: Option<Move>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub twentieth: Option<Move>,
}

/// The change over a year, from the same quarter one year before only (§ 5.2).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Yearly {
    /// End of the period compared with.
    pub against: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenue_pct: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Upcoming,
    Published,
    /// The day is over and no figure is known yet.
    Awaiting,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    pub period_end: NaiveDate,
    pub period_kind: PeriodKind,
    pub label: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announcement_day: Option<NaiveDate>,
    pub date_is_estimate: bool,
    /// Whether what was expected can be placed before the announcement.
    pub chronology_verified: bool,
    pub rows: Vec<Row>,
    pub revisions: Revisions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yearly: Option<Yearly>,
    /// Cash from operations less investments paid, when typed from a release.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_cash_flow: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<Reaction>,
}

/// What is known of a company.
pub struct Input<'a> {
    pub estimates: &'a [Estimate],
    pub reported: &'a [Reported],
    /// Days of publication of Trade Republic, past and to come.
    pub release_days: &'a [NaiveDate],
    /// Finished closes of the stock, and of the comparator in the same currency.
    pub closes: &'a BTreeMap<NaiveDate, f64>,
    pub comparator: &'a BTreeMap<NaiveDate, f64>,
    pub today: NaiveDate,
}

pub fn label(end: NaiveDate, kind: PeriodKind) -> String {
    match kind {
        PeriodKind::Quarter => format!("T{} {}", end.month0() / 3 + 1, end.year()),
        PeriodKind::Half => format!("S{} {}", end.month0() / 6 + 1, end.year()),
        PeriodKind::Year => format!("Exercice {}", end.year()),
    }
}

/// The day of the announcement: the one of the figure, moved to the date of Trade Republic
/// when they are close; else the first one of Trade Republic after the period.
fn announcement(
    end: NaiveDate,
    told: Option<NaiveDate>,
    release_days: &[NaiveDate],
) -> Option<NaiveDate> {
    match told {
        Some(told) => Some(
            release_days
                .iter()
                .copied()
                .map(|day| ((day - told).num_days().abs(), day))
                .filter(|(gap, _)| *gap <= MATCH_DAYS)
                .min()
                .map_or(told, |(_, day)| day),
        ),
        None => {
            let limit = end.checked_add_days(Days::new(PUBLICATION_DAYS))?;
            release_days
                .iter()
                .copied()
                .filter(|day| *day > end && *day <= limit)
                .min()
        }
    }
}

/// Whether an estimate was known before the announcement. With the day alone, the day
/// before at the latest.
fn before_announcement(estimate: &Estimate, day: Option<NaiveDate>, instant: Option<i64>) -> bool {
    match (estimate.stamp.instant(), instant) {
        (Some(known), Some(announced)) => known < announced,
        _ => matches!((estimate.stamp.day(), day), (Some(known), Some(day)) if known < day),
    }
}

fn of_estimate(line: &Estimate, value: f64) -> Figure {
    Figure {
        value,
        provenance: match line.origin {
            Origin::Feed => Provenance::Observed,
            Origin::Import => Provenance::Imported,
            Origin::Manual => Provenance::Manual,
            Origin::Personal => Provenance::Personal,
        },
        source: line.source.clone(),
        symbol: line.symbol.clone(),
        basis: line.basis,
        currency: line.currency.clone(),
        day: line.stamp.day(),
        url: None,
    }
}

fn of_reported(line: &Reported, value: f64) -> Figure {
    Figure {
        value,
        provenance: Provenance::Published,
        source: line.source.clone(),
        symbol: line.symbol.clone(),
        basis: line.basis,
        currency: line.currency.clone(),
        day: line.stamp.day(),
        url: line.url.clone(),
    }
}

/// Why two figures cannot be set against each other, if they cannot. A margin has no
/// currency.
pub fn incompatible(metric: Metric, expected: &Figure, published: &Figure) -> Option<&'static str> {
    if !metric.is_margin()
        && matches!((&expected.currency, &published.currency), (Some(a), Some(b)) if a != b)
    {
        return Some("devises différentes");
    }
    let same_source = expected.source == published.source;
    if same_source && !expected.symbol.is_empty() && expected.symbol != published.symbol {
        return Some("cotations différentes");
    }
    if expected.basis != published.basis {
        return Some("bases comptables différentes ou non précisées");
    }
    // Two services may not count the same thing under the same name.
    if !same_source && expected.basis == Basis::Unknown {
        return Some("sources différentes sans base comptable précisée");
    }
    None
}

fn estimate_value(line: &Estimate, metric: Metric) -> Option<f64> {
    match metric {
        Metric::Eps => line.eps,
        Metric::Revenue => line.revenue,
        _ => None,
    }
}

fn reported_value(line: &Reported, metric: Metric) -> Option<f64> {
    match metric {
        Metric::Eps => line.eps,
        Metric::Revenue => line.revenue,
        Metric::GrossMargin => line.gross_margin,
        Metric::OperatingMargin => line.operating_margin,
    }
}

fn history_value(line: &Reported, metric: Metric) -> Option<f64> {
    match metric {
        Metric::Eps => line.eps_estimate_history,
        Metric::Revenue => line.revenue_estimate_history,
        _ => None,
    }
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// The line of one figure. `published` is oldest first.
fn row(
    metric: Metric,
    estimates: &[&Estimate],
    published: &[&Reported],
    day: Option<NaiveDate>,
    instant: Option<i64>,
) -> Option<Row> {
    // The first figure published by each source, then what it said later.
    let mut firsts: Vec<Figure> = Vec::new();
    let mut restatements: Vec<Figure> = Vec::new();
    let mut lasts: Vec<(String, f64)> = Vec::new();
    for line in published {
        let Some(value) = reported_value(line, metric) else {
            continue;
        };
        match lasts.iter_mut().find(|(source, _)| *source == line.source) {
            None => {
                lasts.push((line.source.clone(), value));
                firsts.push(of_reported(line, value));
            }
            Some((_, last)) => {
                if differs(*last, value) {
                    *last = value;
                    restatements.push(of_reported(line, value));
                }
            }
        }
    }

    // Of each provenance, the last figure known before the announcement.
    let mut candidates: Vec<Figure> = Vec::new();
    for estimate in estimates {
        let Some(value) = estimate_value(estimate, metric) else {
            continue;
        };
        // Once published, only what was known before counts.
        if day.is_some() && !firsts.is_empty() && !before_announcement(estimate, day, instant) {
            continue;
        }
        // Without a date for the announcement, nothing can be placed before it.
        if day.is_none() && !firsts.is_empty() {
            continue;
        }
        let figure = of_estimate(estimate, value);
        candidates.retain(|other| {
            (other.provenance, &other.source) != (figure.provenance, &figure.source)
        });
        candidates.push(figure);
    }
    for line in published {
        if let Some(value) = history_value(line, metric) {
            if !candidates
                .iter()
                .any(|other| other.provenance == Provenance::History && other.source == line.source)
            {
                candidates.push(Figure {
                    provenance: Provenance::History,
                    ..of_reported(line, value)
                });
            }
        }
    }
    candidates.sort_by_key(|figure| figure.provenance);
    if candidates.is_empty() && firsts.is_empty() {
        return None;
    }

    // The most trusted expected figure that can be set against a published one.
    let mut chosen: Option<(Option<Figure>, Option<Figure>)> = None;
    let mut reason = None;
    for expected in candidates
        .iter()
        .filter(|figure| figure.provenance != Provenance::Personal)
    {
        for published in &firsts {
            match incompatible(metric, expected, published) {
                None => {
                    chosen = Some((Some(expected.clone()), Some(published.clone())));
                    break;
                }
                Some(why) => reason = reason.or(Some(why)),
            }
        }
        if chosen.is_some() {
            break;
        }
    }
    let comparable = chosen.is_some();
    let (expected, published_figure) = chosen.unwrap_or_else(|| {
        (
            candidates
                .iter()
                .find(|figure| figure.provenance != Provenance::Personal)
                .cloned(),
            firsts.first().cloned(),
        )
    });
    let (mut gap, mut surprise_pct) = (None, None);
    if let (true, Some(expected), Some(published)) = (comparable, &expected, &published_figure) {
        gap = Some(published.value - expected.value);
        if !metric.is_margin() && expected.value != 0.0 {
            surprise_pct = Some((published.value - expected.value) / expected.value.abs() * 100.0);
        }
        reason = None;
    } else if published_figure.is_some() && expected.is_none() {
        reason = Some(if day.is_none() {
            "chronologie non vérifiée"
        } else {
            "aucun attendu connu avant l'annonce"
        });
    }
    let others = candidates
        .iter()
        .filter(|figure| {
            expected.as_ref().is_none_or(|chosen| {
                figure.provenance == Provenance::Personal || differs(figure.value, chosen.value)
            })
        })
        .cloned()
        .collect();
    Some(Row {
        metric,
        expected,
        others,
        published: published_figure,
        restatements,
        gap,
        surprise_pct,
        reason,
    })
}

/// The successive expectations of a period and what was expected some days before
/// `reference`.
fn revisions(estimates: &[&Estimate], reference: NaiveDate) -> Revisions {
    let points: Vec<RevisionPoint> = estimates
        .iter()
        .filter(|line| line.origin != Origin::Personal)
        .filter_map(|line| {
            Some(RevisionPoint {
                day: line.stamp.day()?,
                eps: line.eps,
                revenue: line.revenue,
            })
        })
        .filter(|point| point.day <= reference)
        .collect();
    let back = BACK
        .iter()
        .map(|&days| {
            let bound = reference.checked_sub_days(Days::new(days));
            Back {
                days,
                known: bound
                    .and_then(|bound| points.iter().rfind(|point| point.day <= bound).cloned()),
            }
        })
        .collect();
    Revisions { points, back }
}

fn pct(from: f64, to: f64) -> Option<f64> {
    (from > 0.0).then(|| (to / from - 1.0) * 100.0)
}

/// How the price moved after the announcement, against the comparator on the same days.
fn reaction(
    closes: &BTreeMap<NaiveDate, f64>,
    comparator: &BTreeMap<NaiveDate, f64>,
    day: NaiveDate,
) -> Option<Reaction> {
    let (&before, &base) = closes.range(..day).next_back()?;
    // A hole of more than a week before the day would not be its reaction.
    if (day - before).num_days() > MATCH_DAYS {
        return None;
    }
    let after: Vec<(NaiveDate, f64)> = closes
        .range(day.checked_add_days(Days::new(1))?..)
        .take(20)
        .map(|(day, close)| (*day, *close))
        .collect();
    let session = |index: usize| -> Option<Move> {
        let &(end, close) = after.get(index)?;
        let moved = pct(base, close)?;
        // Both ends on the very same days, or nothing: one series is never shifted alone.
        let comparator_pct = comparator
            .get(&before)
            .zip(comparator.get(&end))
            .and_then(|(from, to)| pct(*from, *to));
        Some(Move {
            day: end,
            pct: moved,
            comparator_pct,
            relative_points: comparator_pct.map(|other| moved - other),
        })
    };
    let first = session(0)?;
    if (first.day - day).num_days() > MATCH_DAYS {
        return None;
    }
    Some(Reaction {
        before,
        first,
        fifth: session(4),
        twentieth: session(19),
    })
}

/// Every period known of a company, the most recent first.
pub fn periods(input: &Input<'_>) -> Vec<Period> {
    type Lines<'a> = (Vec<&'a Estimate>, Vec<&'a Reported>);
    let mut found: BTreeMap<(NaiveDate, &'static str), Lines<'_>> = BTreeMap::new();
    for line in input.estimates {
        found
            .entry((line.period_end, line.period_kind.as_str()))
            .or_default()
            .0
            .push(line);
    }
    for line in input.reported {
        found
            .entry((line.period_end, line.period_kind.as_str()))
            .or_default()
            .1
            .push(line);
    }
    let mut periods: Vec<Period> = found
        .into_iter()
        .rev()
        .map(|((period_end, kind), (mut estimates, mut published))| {
            let period_kind = PeriodKind::parse(kind).unwrap_or_default();
            estimates.sort_by_key(|line| line.stamp.order());
            published.sort_by_key(|line| line.stamp.order());
            let told = published.iter().find_map(|line| line.effective_day);
            let instant = published.iter().find_map(|line| line.published_at);
            // The date announced for what is not published yet: the latest known.
            let planned = estimates.iter().rev().find_map(|line| line.event_day);
            let is_published = published
                .iter()
                .any(|line| line.eps.is_some() || line.revenue.is_some());
            let day = if is_published {
                announcement(period_end, told, input.release_days).filter(|day| *day <= input.today)
            } else {
                planned.map(|planned| {
                    announcement(period_end, Some(planned), input.release_days).unwrap_or(planned)
                })
            };
            let status = if is_published {
                Status::Published
            } else if day.is_some_and(|day| day < input.today) {
                Status::Awaiting
            } else {
                Status::Upcoming
            };
            let rows = [
                Metric::Eps,
                Metric::Revenue,
                Metric::GrossMargin,
                Metric::OperatingMargin,
            ]
            .into_iter()
            .filter_map(|metric| row(metric, &estimates, &published, day, instant))
            .collect();
            // Revisions stop the day before the announcement.
            let reference = match (status, day) {
                (Status::Published, Some(day)) => day.pred_opt().unwrap_or(day),
                _ => input.today,
            };
            Period {
                period_end,
                period_kind,
                label: label(period_end, period_kind),
                status,
                announcement_day: day,
                date_is_estimate: status != Status::Published
                    && estimates
                        .iter()
                        .rev()
                        .find(|line| line.event_day.is_some())
                        .and_then(|line| line.date_is_estimate)
                        .unwrap_or(false),
                chronology_verified: day.is_some(),
                rows,
                revisions: revisions(&estimates, reference),
                yearly: None,
                free_cash_flow: published.iter().rev().find_map(|line| line.free_cash_flow),
                reaction: day
                    .filter(|_| status == Status::Published)
                    .and_then(|day| reaction(input.closes, input.comparator, day)),
            }
        })
        .collect();
    let changes: Vec<Option<Yearly>> = periods
        .iter()
        .map(|period| yearly(period, &periods))
        .collect();
    for (period, change) in periods.iter_mut().zip(changes) {
        period.yearly = change;
    }
    periods
}

/// The growth of the published figures against the same quarter a year before: same source,
/// base and currency, and a figure above zero to start from.
fn yearly(period: &Period, all: &[Period]) -> Option<Yearly> {
    let before = all.iter().find(|other| {
        let apart = (period.period_end - other.period_end).num_days();
        other.period_kind == period.period_kind && (355..=375).contains(&apart)
    })?;
    let growth = |metric: Metric| {
        let of = |from: &Period| {
            from.rows
                .iter()
                .find(|row| row.metric == metric)
                .and_then(|row| row.published.clone())
        };
        let (now, then) = (of(period)?, of(before)?);
        let comparable = now.source == then.source
            && now.basis == then.basis
            && now.currency == then.currency
            && then.value > 0.0;
        comparable.then(|| (now.value / then.value - 1.0) * 100.0)
    };
    let (eps_pct, revenue_pct) = (growth(Metric::Eps), growth(Metric::Revenue));
    (eps_pct.is_some() || revenue_pct.is_some()).then_some(Yearly {
        against: before.period_end,
        eps_pct,
        revenue_pct,
    })
}

/// Where a consensus falls against a range given by the company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Position {
    /// The consensus is under the range.
    Below,
    Inside,
    Above,
}

/// The outlook the company gave for a period to come.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Guidance {
    pub id: i64,
    pub period_end: NaiveDate,
    pub period_kind: PeriodKind,
    pub metric: Metric,
    pub low: f64,
    pub high: f64,
    pub currency: Option<String>,
    pub basis: Basis,
    pub published_day: NaiveDate,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outlook {
    #[serde(flatten)]
    pub guidance: Guidance,
    pub label: String,
    /// The consensus of the same period known before the outlook was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consensus: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}

/// Sets each outlook against the consensus of its own horizon. No middle of a range is
/// ever presented as a forecast.
pub fn outlooks(guidance: &[Guidance], estimates: &[Estimate]) -> Vec<Outlook> {
    guidance
        .iter()
        .map(|given| {
            let consensus = estimates
                .iter()
                .filter(|line| {
                    line.period_end == given.period_end
                        && line.period_kind == given.period_kind
                        && line.origin != Origin::Personal
                        && line.stamp.day().is_some_and(|day| day < given.published_day)
                        && estimate_value(line, given.metric).is_some()
                        && !matches!((&line.currency, &given.currency), (Some(a), Some(b)) if a != b)
                })
                .max_by_key(|line| line.stamp.order())
                .and_then(|line| {
                    Some(of_estimate(line, estimate_value(line, given.metric)?))
                });
            let position = consensus.as_ref().map(|figure| {
                if figure.value < given.low {
                    Position::Below
                } else if figure.value > given.high {
                    Position::Above
                } else {
                    Position::Inside
                }
            });
            Outlook {
                label: label(given.period_end, given.period_kind),
                guidance: given.clone(),
                consensus,
                position,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::expectations::{read_import, Line, IMPORT_HEADER};

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn lines(rows: &[&str]) -> (Vec<Estimate>, Vec<Reported>) {
        let file = format!("{IMPORT_HEADER}\n{}", rows.join("\n"));
        let mut found = (Vec::new(), Vec::new());
        for (number, line) in read_import(&file, 1_900_000_000).unwrap() {
            match line.unwrap_or_else(|why| panic!("line {number}: {why}")) {
                Line::Estimate(_, estimate) => found.0.push(estimate),
                Line::Reported(_, reported) => found.1.push(reported),
            }
        }
        found
    }

    fn row_of(line: &str, kind: &str, known: &str, eps: &str, revenue: &str) -> String {
        format!(
            "US0000000002;DEMO;{line};2026-10-22;{known};{kind};USD;adjusted;{eps};{revenue};demo"
        )
    }

    fn found(
        estimates: &[Estimate],
        reported: &[Reported],
        closes: &[(&str, f64)],
        index: &[(&str, f64)],
    ) -> Vec<Period> {
        let series = |values: &[(&str, f64)]| {
            values
                .iter()
                .map(|(text, value)| (day(text), *value))
                .collect::<BTreeMap<_, _>>()
        };
        periods(&Input {
            estimates,
            reported,
            release_days: &[],
            closes: &series(closes),
            comparator: &series(index),
            today: day("2026-12-14"),
        })
    }

    fn close(actual: Option<f64>, expected: f64) {
        let actual = actual.expect("a value");
        assert!((actual - expected).abs() < 1e-6, "{actual} ≠ {expected}");
    }

    fn recipe() -> (Vec<String>, Vec<String>) {
        let first = vec![
            row_of(
                "2026-09-30",
                "estimate",
                "2026-10-20T14:00:00Z",
                "1.20",
                "1000000000",
            ),
            row_of(
                "2026-09-30",
                "actual",
                "2026-10-22T21:00:00Z",
                "1.32",
                "980000000",
            ),
        ];
        let later = vec![
            // After the announcement: never taken as expected.
            row_of(
                "2026-09-30",
                "estimate",
                "2026-10-25T10:00:00Z",
                "1.31",
                "979000000",
            ),
            row_of(
                "2026-09-30",
                "actual",
                "2026-11-20T09:00:00Z",
                "1.29",
                "975000000",
            ),
            row_of(
                "2026-12-31",
                "estimate",
                "2026-10-23T10:00:00Z",
                "1.45",
                "1100000000",
            ),
        ];
        (first, later)
    }

    #[test]
    fn the_first_table_stays_the_same_after_what_comes_later() {
        let (first, later) = recipe();
        let owned: Vec<&str> = first.iter().map(String::as_str).collect();
        let (estimates, reported) = lines(&owned);
        let before = found(&estimates, &reported, &[], &[]);
        assert_eq!(before.len(), 1);
        let eps = &before[0].rows[0];
        close(eps.surprise_pct, 10.0);
        close(before[0].rows[1].surprise_pct, -2.0);
        assert_eq!(before[0].status, Status::Published);
        assert_eq!(before[0].label, "T3 2026");

        let all: Vec<&str> = first.iter().chain(&later).map(String::as_str).collect();
        let (estimates, reported) = lines(&all);
        let after = found(&estimates, &reported, &[], &[]);
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].label, "T4 2026");
        let third = &after[1];
        assert_eq!(third.rows[0].expected, eps.expected);
        assert_eq!(third.rows[0].published, eps.published);
        close(third.rows[0].surprise_pct, 10.0);
        assert_eq!(third.rows[0].restatements[0].value, 1.29);
        assert_eq!(third.revisions.points.len(), 1);
    }

    #[test]
    fn takes_nothing_known_on_the_day_of_the_announcement_or_after() {
        for (known, expected) in [
            ("2026-10-21T23:00:00+02:00", true),
            // The same day, before the close: the hour of the announcement is unknown.
            ("2026-10-22T09:00:00+02:00", false),
            ("2026-10-22", false),
            ("2026-10-21", true),
        ] {
            let rows = [
                row_of("2026-09-30", "estimate", known, "1.0", ""),
                row_of("2026-09-30", "actual", "2026-10-23", "1.1", ""),
            ];
            let owned: Vec<&str> = rows.iter().map(String::as_str).collect();
            let (estimates, reported) = lines(&owned);
            let periods = found(&estimates, &reported, &[], &[]);
            assert_eq!(periods[0].rows[0].expected.is_some(), expected, "{known}");
        }
    }

    #[test]
    fn handles_a_loss_a_zero_and_another_currency() {
        let negative = [
            row_of("2026-09-30", "estimate", "2026-10-01", "-1.00", "0"),
            row_of("2026-09-30", "actual", "2026-10-22", "-0.80", "5"),
        ];
        let owned: Vec<&str> = negative.iter().map(String::as_str).collect();
        let (estimates, reported) = lines(&owned);
        let periods = found(&estimates, &reported, &[], &[]);
        close(periods[0].rows[0].surprise_pct, 20.0);
        // Expected at zero: the gap alone.
        close(periods[0].rows[1].gap, 5.0);
        assert_eq!(periods[0].rows[1].surprise_pct, None);

        let currencies = [
            "US0000000002;DEMO;2026-09-30;;2026-10-01;estimate;EUR;adjusted;1.0;;demo",
            "US0000000002;DEMO;2026-09-30;2026-10-22;2026-10-22;actual;USD;adjusted;1.1;;demo",
        ];
        let (estimates, reported) = lines(&currencies);
        let row = &found(&estimates, &reported, &[], &[])[0].rows[0];
        assert_eq!((row.gap, row.reason), (None, Some("devises différentes")));
        assert!(row.expected.is_some() && row.published.is_some());

        let sources = [
            "US0000000002;DEMO;2026-09-30;;2026-10-01;estimate;USD;;1.0;;one",
            "US0000000002;DEMO;2026-09-30;2026-10-22;2026-10-22;actual;USD;;1.1;;two",
        ];
        let (estimates, reported) = lines(&sources);
        let row = &found(&estimates, &reported, &[], &[])[0].rows[0];
        assert_eq!(row.gap, None);
        assert!(row.reason.is_some());
    }

    #[test]
    fn says_when_the_day_of_the_announcement_is_unknown() {
        let rows = [
            "US0000000002;DEMO;2026-09-30;;2026-10-01;estimate;USD;adjusted;1.0;;demo",
            "US0000000002;DEMO;2026-09-30;;2026-10-23;actual;USD;adjusted;1.1;;demo",
        ];
        let (estimates, reported) = lines(&rows);
        let periods = found(&estimates, &reported, &[], &[]);
        assert!(!periods[0].chronology_verified);
        assert_eq!(periods[0].rows[0].expected, None);
        assert_eq!(periods[0].rows[0].reason, Some("chronologie non vérifiée"));
    }

    #[test]
    fn compares_the_move_with_the_index_on_the_same_days() {
        let (first, _) = recipe();
        let owned: Vec<&str> = first.iter().map(String::as_str).collect();
        let (estimates, reported) = lines(&owned);
        let stock = [("2026-10-21", 100.0), ("2026-10-23", 93.0)];
        let index = [("2026-10-21", 200.0), ("2026-10-23", 194.0)];
        let reaction = found(&estimates, &reported, &stock, &index)[0]
            .reaction
            .clone()
            .unwrap();
        assert_eq!(reaction.before, day("2026-10-21"));
        close(Some(reaction.first.pct), -7.0);
        close(reaction.first.comparator_pct, -3.0);
        close(reaction.first.relative_points, -4.0);
        assert_eq!(reaction.fifth, None);
        // The index misses a day: it is not replaced by a neighbour.
        let holed = [("2026-10-20", 200.0), ("2026-10-23", 194.0)];
        let reaction = found(&estimates, &reported, &stock, &holed)[0]
            .reaction
            .clone()
            .unwrap();
        assert_eq!(reaction.first.relative_points, None);
    }

    #[test]
    fn gives_the_revisions_only_as_far_back_as_they_go() {
        let rows = [
            row_of("2026-12-31", "estimate", "2026-11-01", "1.0", ""),
            row_of("2026-12-31", "estimate", "2026-12-10", "1.1", ""),
        ];
        let owned: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (estimates, reported) = lines(&owned);
        let periods = found(&estimates, &reported, &[], &[]);
        let back = &periods[0].revisions.back;
        assert_eq!(back[0].known.as_ref().unwrap().day, day("2026-11-01"));
        assert_eq!(back[1].known.as_ref().unwrap().eps, Some(1.0));
        assert_eq!(back[2].known, None);
    }

    #[test]
    fn grows_from_the_same_quarter_a_year_before_only() {
        let rows = [
            row_of("2025-09-30", "actual", "2025-10-22", "1.0", "800"),
            row_of("2025-12-31", "actual", "2026-01-22", "1.1", "900"),
            row_of("2026-03-31", "actual", "2026-04-22", "1.2", "950"),
            row_of("2026-06-30", "actual", "2026-07-22", "1.3", "960"),
            row_of("2026-09-30", "actual", "2026-10-22", "1.5", "1000"),
        ];
        let owned: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (estimates, reported) = lines(&owned);
        let periods = found(&estimates, &reported, &[], &[]);
        let change = periods[0].yearly.as_ref().unwrap();
        assert_eq!(change.against, day("2025-09-30"));
        close(change.eps_pct, 50.0);
        close(change.revenue_pct, 25.0);
        // Four quarters: the last is never set against the first.
        let short = found(&estimates, &reported[1..], &[], &[]);
        assert_eq!(short[0].yearly, None);
    }

    #[test]
    fn places_the_consensus_against_the_range_of_the_company() {
        let rows = [
            row_of("2026-12-31", "estimate", "2026-10-01", "1.40", ""),
            row_of("2026-12-31", "estimate", "2026-11-01", "1.60", ""),
        ];
        let owned: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (estimates, _) = lines(&owned);
        let guidance = Guidance {
            id: 1,
            period_end: day("2026-12-31"),
            period_kind: PeriodKind::Quarter,
            metric: Metric::Eps,
            low: 1.35,
            high: 1.45,
            currency: Some("USD".into()),
            basis: Basis::Adjusted,
            published_day: day("2026-10-22"),
            url: None,
        };
        let told = outlooks(&[guidance], &estimates);
        // Only what was known when the outlook was given.
        assert_eq!(told[0].consensus.as_ref().unwrap().value, 1.40);
        assert_eq!(told[0].position, Some(Position::Inside));
    }
}
