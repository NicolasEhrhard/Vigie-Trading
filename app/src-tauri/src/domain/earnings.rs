//! Results and dividends shown on the chart (PLAN-4 § 5.3): the dates are those of Trade
//! Republic, the figures those of Yahoo (`docs/yahoo-correspondances.md`).

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;
use serde_json::Value;

use crate::domain::bilan::paris_day;
use crate::domain::dossier::{Metric, Period, Provenance};
use crate::domain::expectations::PeriodKind;
use crate::tr::models::{StockDetails, StockEvent};

const RELEASE: &str = "EARNINGS_RELEASE";
const DIVIDEND: &str = "DIVIDEND";
const MEETING: &str = "ANNUAL_GENERAL_MEETING";
/// A result of Yahoo and a date of Trade Republic this close are the same publication.
const MATCH_DAYS: i64 = 7;
/// Without a date of publication, it is sought this long after the end of the quarter.
const PUBLICATION_DAYS: u64 = 90;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EarningsEvent {
    /// Day of publication (Paris calendar).
    pub day: NaiveDate,
    pub upcoming: bool,
    /// `T3 2026`, after the end of the quarter given by Yahoo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_end: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps_estimate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eps_surprise_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenue: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenue_estimate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revenue_surprise_pct: Option<f64>,
    /// Where the expected figures come from, when the dossier of the period says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate_origin: Option<Provenance>,
    /// Currency of the accounts of the company.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// From the close of the day before to the close of the day after.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DividendEvent {
    pub day: NaiveDate,
    pub upcoming: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct ChartEvents {
    pub earnings: Vec<EarningsEvent>,
    pub dividends: Vec<DividendEvent>,
}

/// A published quarter, as Yahoo gives it.
#[derive(Debug, PartialEq)]
pub struct Quarter {
    pub reported: Option<NaiveDate>,
    pub period_end: NaiveDate,
    pub eps: Option<f64>,
    pub eps_estimate: Option<f64>,
    pub revenue: Option<f64>,
    pub currency: Option<String>,
}

/// The next publication, as Yahoo expects it.
#[derive(Debug, PartialEq)]
pub struct Next {
    pub day: NaiveDate,
    pub period_end: Option<NaiveDate>,
    pub eps_estimate: Option<f64>,
    pub revenue_estimate: Option<f64>,
    pub currency: Option<String>,
    /// Whether Yahoo only supposes the date.
    pub date_is_estimate: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Figures {
    pub quarters: Vec<Quarter>,
    pub next: Option<Next>,
}

/// A number of Yahoo is `{"raw": …}`; a missing one is `{}`.
fn number(value: &Value, name: &str) -> Option<f64> {
    value.get(name)?.get("raw")?.as_f64()
}

/// A day written `{"raw": …, "fmt": "2026-09-30"}`.
fn written_day(value: &Value, name: &str) -> Option<NaiveDate> {
    value.get(name)?.get("fmt")?.as_str()?.parse().ok()
}

/// The day, in Paris, of a time of Yahoo.
fn timed_day(value: &Value) -> Option<NaiveDate> {
    paris_day(value.get("raw")?.as_i64()?)
}

fn list<'a>(value: Option<&'a Value>, pointer: &str) -> &'a [Value] {
    value
        .and_then(|value| value.pointer(pointer))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Reads an answer of `quoteSummary`, or the series that need no token.
pub fn figures(json: &str) -> Figures {
    let Ok(answer) = serde_json::from_str::<Value>(json) else {
        return Figures::default();
    };
    match answer.pointer("/quoteSummary/result/0") {
        Some(result) => summary_figures(result),
        None => Figures {
            quarters: series_quarters(&answer),
            next: None,
        },
    }
}

fn summary_figures(result: &Value) -> Figures {
    let result = Some(result);
    let history = list(result, "/earningsHistory/history");
    let chart = list(result, "/earnings/earningsChart/quarterly");
    let financials = list(result, "/earnings/financialsChart/quarterly");
    let currency = result
        .and_then(|r| r.pointer("/earnings/financialCurrency"))
        .or_else(|| history.first().and_then(|line| line.get("currency")))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let mut quarters: Vec<Quarter> = chart
        .iter()
        .filter_map(|line| {
            let quarter = line.get("fiscalQuarter").and_then(Value::as_str);
            let revenue = financials
                .iter()
                .find(|other| {
                    quarter.is_some()
                        && other.get("fiscalQuarter").and_then(Value::as_str) == quarter
                })
                .and_then(|other| number(other, "revenue"));
            Some(Quarter {
                reported: line.get("reportedDate").and_then(timed_day),
                period_end: written_day(line, "periodEndDate")?,
                eps: number(line, "actual"),
                eps_estimate: number(line, "estimate"),
                revenue,
                currency: currency.clone(),
            })
        })
        .collect();
    // Same figures without the date of publication.
    if quarters.is_empty() {
        quarters = history
            .iter()
            .filter_map(|line| {
                Some(Quarter {
                    reported: None,
                    period_end: written_day(line, "quarter")?,
                    eps: number(line, "epsActual"),
                    eps_estimate: number(line, "epsEstimate"),
                    revenue: None,
                    currency: currency.clone(),
                })
            })
            .collect();
    }

    let next = result
        .and_then(|r| r.pointer("/calendarEvents/earnings"))
        .and_then(|calendar| {
            Some(Next {
                day: timed_day(calendar.get("earningsDate")?.get(0)?)?,
                period_end: result
                    .and_then(|r| r.pointer("/earnings/earningsChart"))
                    .and_then(|chart| written_day(chart, "currentPeriodEndDate")),
                eps_estimate: number(calendar, "earningsAverage"),
                revenue_estimate: number(calendar, "revenueAverage"),
                currency: currency.clone(),
                date_is_estimate: calendar
                    .get("isEarningsDateEstimate")
                    .and_then(Value::as_bool),
            })
        });
    Figures { quarters, next }
}

fn series_quarters(answer: &Value) -> Vec<Quarter> {
    let mut quarters: BTreeMap<NaiveDate, Quarter> = BTreeMap::new();
    for series in list(Some(answer), "/timeseries/result") {
        for name in ["quarterlyDilutedEPS", "quarterlyTotalRevenue"] {
            for point in list(Some(series), &format!("/{name}")) {
                let end = point
                    .get("asOfDate")
                    .and_then(Value::as_str)
                    .and_then(|day| day.parse().ok());
                let (Some(end), Some(value)) = (end, number(point, "reportedValue")) else {
                    continue;
                };
                let quarter = quarters.entry(end).or_insert_with(|| Quarter {
                    reported: None,
                    period_end: end,
                    eps: None,
                    eps_estimate: None,
                    revenue: None,
                    currency: point
                        .get("currencyCode")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                });
                if name == "quarterlyDilutedEPS" {
                    quarter.eps = Some(value);
                } else {
                    quarter.revenue = Some(value);
                }
            }
        }
    }
    quarters.into_values().collect()
}

fn event_day(event: &StockEvent) -> Option<NaiveDate> {
    paris_day((event.timestamp? / 1000.0) as i64)
}

fn events_of<'a>(details: &'a StockDetails, kind: &'a str) -> impl Iterator<Item = &'a StockEvent> {
    details
        .past_events
        .iter()
        .chain(&details.events)
        .filter(move |event| event.kind.as_deref() == Some(kind))
}

/// The days of publication known to Trade Republic, oldest first.
pub fn release_days(details: &StockDetails) -> Vec<NaiveDate> {
    let mut days: Vec<NaiveDate> = events_of(details, RELEASE).filter_map(event_day).collect();
    days.sort();
    days.dedup();
    days
}

/// `T3 2026`: the calendar quarter in which the quarter of the company ends.
fn period_label(end: NaiveDate) -> String {
    format!("T{} {}", end.month0() / 3 + 1, end.year())
}

/// How far the published figure is from the expected one, in percent.
fn surprise(published: Option<f64>, expected: Option<f64>) -> Option<f64> {
    let (published, expected) = (published?, expected?);
    (expected != 0.0).then(|| (published - expected) / expected.abs() * 100.0)
}

/// From the last close before the day to the first close after it. `closes` holds
/// finished days only.
fn reaction(closes: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<f64> {
    let (_, &before) = closes.range(..day).next_back()?;
    let (_, &after) = closes.range(day.checked_add_days(Days::new(1))?..).next()?;
    (before > 0.0).then(|| (after / before - 1.0) * 100.0)
}

/// Takes out of `days` the one closest to `day`, at most a week away.
fn take_closest(days: &mut Vec<NaiveDate>, day: NaiveDate) -> Option<NaiveDate> {
    let (index, _) = days
        .iter()
        .enumerate()
        .map(|(index, other)| (index, (*other - day).num_days().abs()))
        .filter(|(_, gap)| *gap <= MATCH_DAYS)
        .min_by_key(|(_, gap)| *gap)?;
    Some(days.remove(index))
}

/// Takes out of `days` the first one after the end of a quarter.
fn take_following(days: &mut Vec<NaiveDate>, end: NaiveDate) -> Option<NaiveDate> {
    let limit = end.checked_add_days(Days::new(PUBLICATION_DAYS))?;
    let index = days.iter().position(|day| *day > end && *day <= limit)?;
    Some(days.remove(index))
}

fn earnings_events(
    details: &StockDetails,
    figures: Figures,
    closes: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> Vec<EarningsEvent> {
    // Days of Trade Republic that no result of Yahoo has claimed yet.
    let mut days = release_days(details);
    let mut events = Vec::new();
    for quarter in figures.quarters {
        let day = match quarter.reported {
            Some(reported) => Some(take_closest(&mut days, reported).unwrap_or(reported)),
            None => take_following(&mut days, quarter.period_end),
        };
        let Some(day) = day else {
            continue;
        };
        events.push(EarningsEvent {
            day,
            period: Some(period_label(quarter.period_end)),
            period_end: Some(quarter.period_end),
            eps: quarter.eps,
            eps_estimate: quarter.eps_estimate,
            eps_surprise_pct: surprise(quarter.eps, quarter.eps_estimate),
            revenue: quarter.revenue,
            currency: quarter.currency,
            ..Default::default()
        });
    }

    // A calendar that is late may still announce what has just been published.
    let next = figures.next.filter(|next| {
        next.day >= today
            && !events
                .iter()
                .any(|event| (event.day - next.day).num_days().abs() <= MATCH_DAYS)
    });
    if let Some(next) = next {
        let mut ahead: Vec<NaiveDate> = days.iter().copied().filter(|day| *day >= today).collect();
        let announced = !ahead.is_empty();
        // The date of Yahoo only counts when Trade Republic announces none.
        let day = match take_closest(&mut ahead, next.day) {
            Some(day) => {
                days.retain(|other| *other != day);
                Some(day)
            }
            None => (!announced).then_some(next.day),
        };
        if let Some(day) = day {
            events.push(EarningsEvent {
                day,
                upcoming: true,
                period: next.period_end.map(period_label),
                period_end: next.period_end,
                eps_estimate: next.eps_estimate,
                revenue_estimate: next.revenue_estimate,
                currency: next.currency,
                ..Default::default()
            });
        }
    }

    events.extend(days.into_iter().map(|day| EarningsEvent {
        day,
        upcoming: day >= today,
        ..Default::default()
    }));
    for event in &mut events {
        event.revenue_surprise_pct = surprise(event.revenue, event.revenue_estimate);
        if !event.upcoming {
            event.reaction_pct = reaction(closes, event.day);
        }
    }
    events.sort_by_key(|event| event.day);
    events
}

/// Gives each publication the figures of its dossier, so that the chart, the sheet and
/// Claude tell the same ones (PLAN-5 § 5.1).
pub fn apply_dossier(events: &mut [EarningsEvent], periods: &[Period]) {
    for event in events {
        let Some(period) = event.period_end.and_then(|end| {
            periods
                .iter()
                .find(|p| p.period_end == end && p.period_kind == PeriodKind::Quarter)
        }) else {
            continue;
        };
        for row in &period.rows {
            let expected = row.expected.as_ref().map(|figure| figure.value);
            let published = row.published.as_ref().map(|figure| figure.value);
            match row.metric {
                Metric::Eps => {
                    event.eps = published.or(event.eps);
                    event.eps_estimate = expected;
                    event.eps_surprise_pct = row.surprise_pct;
                }
                Metric::Revenue => {
                    event.revenue = published.or(event.revenue);
                    event.revenue_estimate = expected;
                    event.revenue_surprise_pct = row.surprise_pct;
                }
                Metric::GrossMargin | Metric::OperatingMargin => continue,
            }
            if let Some(figure) = &row.expected {
                event.estimate_origin = Some(figure.provenance);
            }
        }
    }
}

fn dividend_events(details: &StockDetails, today: NaiveDate) -> Vec<DividendEvent> {
    let mut events: Vec<DividendEvent> = events_of(details, DIVIDEND)
        .filter_map(|event| {
            let day = event_day(event)?;
            let dividend = event.dividend.as_ref();
            Some(DividendEvent {
                day,
                upcoming: day >= today,
                amount: dividend.and_then(|dividend| dividend.amount),
                currency: dividend.and_then(|dividend| dividend.amount_currency.clone()),
            })
        })
        .collect();
    events.sort_by_key(|event| event.day);
    // The same one may be listed both as past and as to come.
    events.dedup();
    events
}

/// What a line of the calendar of an instrument is about (§ 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CalendarKind {
    Earnings,
    DividendEx,
    DividendPay,
    Agm,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarEntry {
    pub day: NaiveDate,
    pub kind: CalendarKind,
    /// Per share, for a dividend.
    pub amount: Option<f64>,
    pub currency: Option<String>,
}

/// Every dated event known of an instrument, past and to come, oldest first.
pub fn calendar(
    details: &StockDetails,
    yahoo: Option<&str>,
    today: NaiveDate,
) -> Vec<CalendarEntry> {
    let plain = |day, kind| CalendarEntry {
        day,
        kind,
        amount: None,
        currency: None,
    };
    let published = earnings_events(
        details,
        yahoo.map(figures).unwrap_or_default(),
        &BTreeMap::new(),
        today,
    );
    let mut entries: Vec<CalendarEntry> = published
        .iter()
        .map(|event| plain(event.day, CalendarKind::Earnings))
        .collect();
    entries.extend(
        events_of(details, MEETING)
            .filter_map(event_day)
            .map(|day| plain(day, CalendarKind::Agm)),
    );

    // A dividend is told in the events, in the list of dividends and as the one expected.
    let in_events = events_of(details, DIVIDEND).filter_map(|event| {
        event
            .dividend
            .as_ref()
            .map(|dividend| (event_day(event), dividend))
    });
    let listed = details
        .dividends
        .iter()
        .chain(&details.expected_dividend)
        .map(|dividend| (None, dividend));
    let written = |day: &Option<String>| day.as_deref().and_then(|day| day.parse().ok());
    for (event_day, dividend) in in_events.chain(listed) {
        let dated = |day, kind| CalendarEntry {
            day,
            kind,
            amount: dividend.amount,
            currency: dividend.amount_currency.clone(),
        };
        if let Some(day) = written(&dividend.ex_date).or(event_day) {
            entries.push(dated(day, CalendarKind::DividendEx));
        }
        if let Some(day) = written(&dividend.payment_date) {
            entries.push(dated(day, CalendarKind::DividendPay));
        }
    }
    entries.sort_by(|a, b| {
        (a.day, a.kind)
            .cmp(&(b.day, b.kind))
            .then(a.amount.unwrap_or(0.0).total_cmp(&b.amount.unwrap_or(0.0)))
    });
    entries.dedup();
    entries
}

/// The events of an instrument. `yahoo` is the answer kept for it; `closes` its closes of
/// the finished days.
pub fn chart_events(
    details: &StockDetails,
    yahoo: Option<&str>,
    closes: &BTreeMap<NaiveDate, f64>,
    today: NaiveDate,
) -> ChartEvents {
    ChartEvents {
        earnings: earnings_events(
            details,
            yahoo.map(figures).unwrap_or_default(),
            closes,
            today,
        ),
        dividends: dividend_events(details, today),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSLA: &str = include_str!("../../../docs/yahoo-samples/quoteSummary-TSLA.json");
    const TTE: &str = include_str!("../../../docs/yahoo-samples/quoteSummary-TTE.PA.json");
    const TSLA_SERIES: &str = include_str!("../../../docs/yahoo-samples/timeseries-TSLA.json");
    const TR_TSLA: &str = include_str!("../../../docs/tr-samples/stockDetails-us.json");
    const TR_TTE: &str = include_str!("../../../docs/tr-samples/stockDetails-fr.json");

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn details(json: &str) -> StockDetails {
        serde_json::from_str(json).unwrap()
    }

    fn releases(days: &[&str]) -> StockDetails {
        StockDetails {
            events: days
                .iter()
                .map(|text| StockEvent {
                    timestamp: Some(
                        day(text)
                            .and_hms_opt(12, 0, 0)
                            .unwrap()
                            .and_utc()
                            .timestamp_millis() as f64,
                    ),
                    kind: Some(RELEASE.into()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn quarter(end: &str, reported: Option<&str>, eps: f64, expected: Option<f64>) -> Quarter {
        Quarter {
            reported: reported.map(day),
            period_end: day(end),
            eps: Some(eps),
            eps_estimate: expected,
            revenue: None,
            currency: None,
        }
    }

    fn close(actual: Option<f64>, expected: f64) {
        let actual = actual.expect("a value");
        assert!((actual - expected).abs() < 0.01, "{actual} ≠ {expected}");
    }

    #[test]
    fn reads_the_past_events_of_trade_republic() {
        let tte = details(TR_TTE);
        assert_eq!(tte.past_events.len(), 77);
        let days = release_days(&tte);
        assert!(days.len() > 10);
        assert!(days.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn matches_a_result_to_a_date_a_week_away_at_most() {
        let tr = releases(&["2026-04-30", "2026-07-30", "2026-10-29"]);
        let figures = Figures {
            quarters: vec![
                quarter("2026-03-31", Some("2026-04-23"), 1.0, None),
                quarter("2026-06-30", Some("2026-07-22"), 1.0, None),
            ],
            next: None,
        };
        let events = earnings_events(&tr, figures, &BTreeMap::new(), day("2026-12-03"));
        let seen: Vec<(String, bool)> = events
            .iter()
            .map(|event| (event.day.to_string(), event.eps.is_some()))
            .collect();
        let expected = [
            ("2026-04-30", true),
            // Eight days away: the result keeps its own date.
            ("2026-07-22", true),
            ("2026-07-30", false),
            ("2026-10-29", false),
        ]
        .map(|(day, figured)| (day.to_owned(), figured));
        assert_eq!(seen, expected);
    }

    #[test]
    fn computes_the_surprise_against_the_size_of_the_estimate() {
        close(surprise(Some(0.5), Some(0.45)), 11.11);
        close(surprise(Some(-0.1), Some(-0.2)), 50.0);
        assert_eq!(surprise(Some(1.0), Some(0.0)), None);
        assert_eq!(surprise(Some(1.0), None), None);
        assert_eq!(surprise(None, Some(1.0)), None);
    }

    #[test]
    fn names_the_quarter_after_its_end() {
        assert_eq!(period_label(day("2026-03-31")), "T1 2026");
        assert_eq!(period_label(day("2026-06-30")), "T2 2026");
        assert_eq!(period_label(day("2026-09-30")), "T3 2026");
        assert_eq!(period_label(day("2025-12-31")), "T4 2025");
        // A shifted year keeps the calendar quarter.
        assert_eq!(period_label(day("2026-04-26")), "T2 2026");
    }

    #[test]
    fn measures_the_price_from_the_day_before_to_the_day_after() {
        let closes: BTreeMap<NaiveDate, f64> = [
            ("2026-10-16", 90.0),
            ("2026-10-20", 100.0),
            ("2026-10-21", 120.0),
            ("2026-10-22", 104.2),
        ]
        .into_iter()
        .map(|(text, price)| (day(text), price))
        .collect();
        close(reaction(&closes, day("2026-10-21")), 4.2);
        // On a Saturday: from Friday to Tuesday.
        close(reaction(&closes, day("2026-10-17")), 11.11);
        // Nothing after, or nothing before.
        assert_eq!(reaction(&closes, day("2026-10-22")), None);
        assert_eq!(reaction(&closes, day("2026-10-16")), None);
    }

    #[test]
    fn dates_the_results_of_the_sample_of_tesla() {
        let closes: BTreeMap<NaiveDate, f64> = [("2026-10-20", 200.0), ("2026-10-22", 210.0)]
            .into_iter()
            .map(|(text, price)| (day(text), price))
            .collect();
        let events = chart_events(&details(TR_TSLA), Some(TSLA), &closes, day("2026-12-03"));
        let third = events
            .earnings
            .iter()
            .find(|event| event.period.as_deref() == Some("T3 2026"))
            .unwrap();
        assert!(!third.upcoming);
        assert_eq!(third.day, day("2026-10-21"));
        assert_eq!(third.period_end, Some(day("2026-09-30")));
        assert_eq!(third.eps, Some(0.48));
        assert_eq!(third.eps_estimate, Some(0.45114));
        close(third.eps_surprise_pct, 6.40);
        assert_eq!(third.revenue, Some(28_046_000_000.0));
        assert_eq!(third.revenue_estimate, None);
        assert_eq!(third.currency.as_deref(), Some("USD"));
        close(third.reaction_pct, 5.0);

        // The next one keeps the date of Trade Republic, a day before that of Yahoo; the
        // later ones that Trade Republic announces have no figure.
        let coming: Vec<&EarningsEvent> = events
            .earnings
            .iter()
            .filter(|event| event.upcoming)
            .collect();
        assert!(coming[1..].iter().all(|event| event.eps_estimate.is_none()));
        assert_eq!(coming[0].day, day("2027-01-26"));
        assert_eq!(coming[0].period.as_deref(), Some("T4 2026"));
        assert_eq!(coming[0].eps_estimate, Some(0.50473));
        assert_eq!(coming[0].revenue_estimate, Some(29_097_152_960.0));
        assert_eq!(coming[0].eps, None);
        assert_eq!(coming[0].reaction_pct, None);

        // Four quarters have figures; the older dates stand alone.
        let figured = events.earnings.iter().filter(|e| e.eps.is_some()).count();
        assert_eq!(figured, 4);
        assert!(events.earnings.len() > 5);
        assert!(events.earnings.windows(2).all(|w| w[0].day < w[1].day));
    }

    #[test]
    fn lists_the_dividends_of_trade_republic() {
        let events = chart_events(
            &details(TR_TTE),
            Some(TTE),
            &BTreeMap::new(),
            day("2026-12-03"),
        );
        let coming: Vec<&DividendEvent> = events.dividends.iter().filter(|d| d.upcoming).collect();
        assert_eq!(coming[0].day, day("2026-12-31"));
        assert_eq!(coming[0].amount, Some(0.9));
        assert_eq!(coming[0].currency.as_deref(), Some("EUR"));
        assert!(events.dividends.iter().any(|d| !d.upcoming));
        // The accounts of this company are in dollars.
        assert!(events
            .earnings
            .iter()
            .any(|e| e.eps == Some(4.03) && e.currency.as_deref() == Some("USD")));
    }

    #[test]
    fn keeps_the_dates_when_yahoo_gives_no_figure() {
        let tr = releases(&["2026-10-21", "2027-01-26"]);
        let events = chart_events(&tr, None, &BTreeMap::new(), day("2026-12-03"));
        assert_eq!(events.earnings.len(), 2);
        assert!(!events.earnings[0].upcoming);
        assert!(events.earnings[1].upcoming);
        assert!(events
            .earnings
            .iter()
            .all(|e| e.eps.is_none() && e.period.is_none()));
        assert!(events.dividends.is_empty());
    }

    #[test]
    fn a_late_calendar_neither_hides_nor_repeats_a_publication() {
        let expected = |day_text: &str| Next {
            day: day(day_text),
            period_end: None,
            eps_estimate: Some(1.0),
            revenue_estimate: None,
            currency: None,
            date_is_estimate: None,
        };
        let today = day("2026-10-22");
        // Published the day before, still announced for today.
        let figures = Figures {
            quarters: vec![quarter("2026-09-30", Some("2026-10-21"), 1.0, None)],
            next: Some(expected("2026-10-22")),
        };
        let events = earnings_events(&releases(&[]), figures, &BTreeMap::new(), today);
        assert_eq!(events.len(), 1);
        // A past date of Trade Republic close to what Yahoo announces is kept.
        let figures = Figures {
            quarters: Vec::new(),
            next: Some(expected("2026-10-23")),
        };
        let events = earnings_events(
            &releases(&["2026-10-20", "2027-01-26"]),
            figures,
            &BTreeMap::new(),
            today,
        );
        let days: Vec<String> = events.iter().map(|event| event.day.to_string()).collect();
        assert_eq!(days, ["2026-10-20", "2027-01-26"]);
    }

    #[test]
    fn uses_the_dates_of_yahoo_when_trade_republic_has_none() {
        let events = chart_events(
            &StockDetails::default(),
            Some(TSLA),
            &BTreeMap::new(),
            day("2026-12-03"),
        );
        assert_eq!(events.earnings.len(), 5);
        assert_eq!(events.earnings[4].day, day("2027-01-27"));
        assert!(events.earnings[4].upcoming);
    }

    #[test]
    fn places_the_series_without_a_token_on_the_dates_of_trade_republic() {
        let events = chart_events(
            &details(TR_TSLA),
            Some(TSLA_SERIES),
            &BTreeMap::new(),
            day("2026-12-03"),
        );
        let third = events
            .earnings
            .iter()
            .find(|event| event.period.as_deref() == Some("T3 2026"))
            .unwrap();
        assert_eq!(third.day, day("2026-10-21"));
        assert_eq!(third.revenue, Some(28_046_000_000.0));
        assert_eq!(third.eps, None);
    }
}
