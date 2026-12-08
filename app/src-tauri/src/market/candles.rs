//! Cached candles, completed from the last known one, and weekly and monthly candles (§ 6.5).

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use serde::Serialize;
use tokio::sync::watch;
use tokio::time::sleep;

use crate::db::repo::{self, SourceRow};
use crate::error::AppError;
use crate::market::{Market, BINANCE};

const DAY: i64 = 86_400;
/// Keeps the oldest request inside the depth the services accept.
const DEPTH_MARGIN: i64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Candle {
    /// Opening time, unix seconds UTC.
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

/// The stored units. Weekly and monthly candles are computed from the daily ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    M1,
    M5,
    M15,
    H1,
    D1,
}

impl Interval {
    pub const ALL: [Interval; 5] = [
        Interval::M1,
        Interval::M5,
        Interval::M15,
        Interval::H1,
        Interval::D1,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Interval::M1 => "1m",
            Interval::M5 => "5m",
            Interval::M15 => "15m",
            Interval::H1 => "1h",
            Interval::D1 => "1d",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|i| i.as_str() == text)
    }

    /// How far back candles are kept; `None` keeps everything.
    pub fn depth_days(self) -> Option<i64> {
        match self {
            Interval::M1 => Some(30),
            Interval::M5 | Interval::M15 => Some(60),
            Interval::H1 => Some(730),
            Interval::D1 => None,
        }
    }

    /// Age under which the cache is not completed.
    fn freshness_secs(self) -> i64 {
        match self {
            Interval::M1 => 60,
            Interval::M5 | Interval::M15 => 120,
            Interval::H1 => 600,
            Interval::D1 => 300,
        }
    }
}

/// The series currently on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Displayed {
    pub isin: String,
    /// Unit asked by the screen, weekly and monthly included.
    pub unit: String,
    pub source: String,
    pub symbol: String,
    pub interval: Interval,
}

impl Displayed {
    /// How often its last candles are asked again.
    fn update_every(&self) -> Duration {
        let seconds = match self.interval {
            Interval::D1 => 300,
            _ if self.source == BINANCE => 30,
            _ => 60,
        };
        Duration::from_secs(seconds)
    }
}

/// Keeps the series on screen up to date, only while the window is visible.
pub async fn keep_updated(
    market: Arc<Market>,
    mut displayed: watch::Receiver<Option<Displayed>>,
    window_visible: impl Fn() -> bool,
    updated: impl Fn(&Displayed),
) {
    loop {
        let current = displayed.borrow_and_update().clone();
        let Some(series) = current else {
            if displayed.changed().await.is_err() {
                return;
            }
            continue;
        };
        tokio::select! {
            _ = sleep(series.update_every()) => {
                if !window_visible() {
                    continue;
                }
                // A failure is recorded by the request itself.
                let refreshed = market
                    .refresh(&series.source, &series.symbol, series.interval, true)
                    .await;
                if refreshed.is_ok() {
                    updated(&series);
                }
            }
            changed = displayed.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

/// Where to start the request, given the last cached candle.
fn request_start(interval: Interval, last: Option<i64>, now: i64) -> i64 {
    let oldest = interval
        .depth_days()
        .map_or(0, |days| now - days * DAY + DEPTH_MARGIN);
    match last {
        // Asked again: the last candle may have been incomplete.
        Some(last) => last.max(oldest),
        None => oldest,
    }
}

/// Start of the period replaced by new candles beginning at `first`.
fn replaced_from(interval: Interval, first: i64) -> i64 {
    if interval != Interval::D1 {
        return first;
    }
    // The candle of the day in progress changes its time as the day goes on.
    DateTime::from_timestamp(first, 0)
        .and_then(|date| midnight_paris(date.with_timezone(&Paris).date_naive()))
        .unwrap_or(first)
}

pub(crate) fn midnight_paris(day: NaiveDate) -> Option<i64> {
    Paris
        .from_local_datetime(&day.and_time(NaiveTime::MIN))
        .earliest()
        .map(|date| date.timestamp())
}

/// Makes longer candles from the daily ones.
pub type Grouping = fn(&[Candle]) -> Vec<Candle>;

/// The stored unit behind a unit of the chart, and how its candles are grouped, if they are.
pub fn chart_unit(unit: &str) -> Option<(Interval, Option<Grouping>)> {
    match unit {
        "1w" => Some((Interval::D1, Some(weekly))),
        "1mo" => Some((Interval::D1, Some(monthly))),
        _ => Interval::parse(unit).map(|interval| (interval, None)),
    }
}

/// Weeks from Monday to Sunday, Paris time. `daily` must be in time order.
pub fn weekly(daily: &[Candle]) -> Vec<Candle> {
    grouped(daily, |day| {
        let since_monday = u64::from(day.weekday().num_days_from_monday());
        day.checked_sub_days(Days::new(since_monday))
    })
}

/// Calendar months, Paris time. `daily` must be in time order.
pub fn monthly(daily: &[Candle]) -> Vec<Candle> {
    grouped(daily, |day| day.with_day(1))
}

/// One candle for the days that `first_day` brings to the same one.
fn grouped(daily: &[Candle], first_day: fn(NaiveDate) -> Option<NaiveDate>) -> Vec<Candle> {
    let mut groups: Vec<Candle> = Vec::new();
    for candle in daily {
        let Some(start) = DateTime::from_timestamp(candle.t, 0)
            .and_then(|date| midnight_paris(first_day(date.with_timezone(&Paris).date_naive())?))
        else {
            continue;
        };
        match groups.last_mut() {
            Some(group) if group.t == start => {
                group.h = group.h.max(candle.h);
                group.l = group.l.min(candle.l);
                group.c = candle.c;
                group.v += candle.v;
            }
            _ => groups.push(Candle {
                t: start,
                ..*candle
            }),
        }
    }
    groups
}

impl Market {
    /// Completes the cache when it is old enough, or always when orce is set.
    /// Returns whether new candles were asked for. Failures are recorded and returned.
    pub async fn refresh(
        &self,
        source: &str,
        symbol: &str,
        interval: Interval,
        force: bool,
    ) -> Result<bool, AppError> {
        let now = Utc::now().timestamp();
        let key = (source.to_owned(), symbol.to_owned());
        let (key_source, key_symbol) = key.clone();
        let (fetched_at, last) = self
            .db
            .call(move |conn| {
                let unit = interval.as_str();
                Ok((
                    repo::candle_fetched_at(conn, &key_source, &key_symbol, unit)?,
                    repo::candle_last_ts(conn, &key_source, &key_symbol, unit)?,
                ))
            })
            .await?;
        if !force && fetched_at.is_some_and(|at| now - at < interval.freshness_secs()) {
            return Ok(false);
        }
        let start = request_start(interval, last, now);
        let (candles, currency) = if source == BINANCE {
            let candles = self.binance_history(symbol, interval, start).await?;
            (candles, None)
        } else {
            let history = self.yahoo_history(symbol, interval, start, now).await?;
            (history.candles, history.currency)
        };
        let prune_before = interval.depth_days().map(|days| now - days * DAY);
        let from = candles
            .first()
            .map(|first| replaced_from(interval, first.t));
        let (source, symbol) = (source.to_owned(), symbol.to_owned());
        self.db
            .call(move |conn| {
                if let Some(currency) = &currency {
                    repo::source_currency_set(conn, &source, &symbol, currency)?;
                }
                repo::candles_store(
                    conn,
                    &source,
                    &symbol,
                    interval.as_str(),
                    from,
                    &candles,
                    prune_before,
                    now,
                )
            })
            .await?;
        if interval == Interval::D1 {
            self.daily_updated(&key.0, &key.1);
        }
        Ok(true)
    }

    /// The first of these exchanges that has candles in this unit, asking for those never
    /// read. The order is kept, so the preferred one wins.
    pub async fn first_with_candles(
        &self,
        sources: Vec<SourceRow>,
        interval: Interval,
    ) -> Result<Option<SourceRow>, AppError> {
        for row in sources {
            if self
                .cached(&row.source, &row.symbol, interval)
                .await?
                .is_empty()
            {
                // A failure is recorded by the request; the next exchange may answer.
                let _ = self
                    .refresh(&row.source, &row.symbol, interval, false)
                    .await;
            }
            if !self
                .cached(&row.source, &row.symbol, interval)
                .await?
                .is_empty()
            {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }

    /// The cached candles, oldest first.
    pub async fn cached(
        &self,
        source: &str,
        symbol: &str,
        interval: Interval,
    ) -> Result<Vec<Candle>, AppError> {
        let (source, symbol) = (source.to_owned(), symbol.to_owned());
        self.db
            .call(move |conn| repo::candles(conn, &source, &symbol, interval.as_str()))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, number: u32, value: f64) -> Candle {
        Candle {
            // 09:00 in Paris, as an exchange would give it.
            t: Utc
                .with_ymd_and_hms(2026, month, number, 8, 0, 0)
                .unwrap()
                .timestamp(),
            o: value,
            h: value + 2.0,
            l: value - 2.0,
            c: value + 1.0,
            v: 10.0,
        }
    }

    #[test]
    fn builds_weeks_from_ten_days() {
        let days = [
            day(11, 16, 10.0),
            day(11, 17, 11.0),
            day(11, 18, 9.0),
            day(11, 19, 12.0),
            day(11, 20, 13.0),
            day(11, 23, 14.0),
            day(11, 24, 20.0),
            day(11, 25, 15.0),
            day(11, 26, 16.0),
            day(11, 30, 17.0),
        ];
        let weeks = weekly(&days);
        assert_eq!(weeks.len(), 3);

        let first = weeks[0];
        let monday = Utc.with_ymd_and_hms(2026, 11, 15, 23, 0, 0).unwrap();
        assert_eq!(first.t, monday.timestamp());
        assert_eq!(
            (first.o, first.h, first.l, first.c),
            (10.0, 15.0, 7.0, 14.0)
        );
        assert_eq!(first.v, 50.0);

        assert_eq!((weeks[1].o, weeks[1].h, weeks[1].c), (14.0, 22.0, 17.0));
        assert_eq!(weeks[1].v, 40.0);
        assert_eq!((weeks[2].o, weeks[2].c, weeks[2].v), (17.0, 18.0, 10.0));
    }

    #[test]
    fn builds_months_from_days() {
        let days = [
            day(10, 29, 10.0),
            day(10, 30, 12.0),
            day(11, 2, 20.0),
            day(11, 30, 15.0),
            day(12, 1, 30.0),
        ];
        let months = monthly(&days);
        assert_eq!(months.len(), 3);

        let first = months[0];
        // Midnight in Paris on the first of October, still in summer time.
        let start = Utc.with_ymd_and_hms(2026, 9, 30, 22, 0, 0).unwrap();
        assert_eq!(first.t, start.timestamp());
        assert_eq!(
            (first.o, first.h, first.l, first.c, first.v),
            (10.0, 14.0, 8.0, 13.0, 20.0)
        );

        assert_eq!(
            (months[1].o, months[1].h, months[1].l, months[1].c),
            (20.0, 22.0, 13.0, 16.0)
        );
        assert_eq!((months[2].o, months[2].c, months[2].v), (30.0, 31.0, 10.0));
    }

    #[test]
    fn knows_the_units_of_the_chart() {
        let stored = |unit| chart_unit(unit).map(|(interval, group)| (interval, group.is_some()));
        assert_eq!(stored("5m"), Some((Interval::M5, false)));
        assert_eq!(stored("1d"), Some((Interval::D1, false)));
        assert_eq!(stored("1w"), Some((Interval::D1, true)));
        assert_eq!(stored("1mo"), Some((Interval::D1, true)));
        assert_eq!(stored("1y"), None);
    }

    #[test]
    fn asks_from_the_last_candle_within_the_depth() {
        let now = 1_796_000_000;
        assert_eq!(request_start(Interval::D1, None, now), 0);
        assert_eq!(request_start(Interval::D1, Some(500), now), 500);
        let oldest = now - 30 * DAY + DEPTH_MARGIN;
        assert_eq!(request_start(Interval::M1, None, now), oldest);
        assert_eq!(request_start(Interval::M1, Some(5), now), oldest);
        assert_eq!(request_start(Interval::M1, Some(now - 60), now), now - 60);
    }

    #[tokio::test]
    async fn finds_the_first_exchange_with_candles() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = crate::db::Db::open_in_memory().unwrap();
        let errors = crate::error::ErrorLog::new(db.clone(), || {});
        let market = Market::new(db.clone(), errors).unwrap();
        let now = Utc::now().timestamp();
        // Both were just read, so nothing is asked on the network.
        db.call(move |conn| {
            let candle = day(11, 30, 1.0);
            repo::candles_store(conn, "YAHOO", "NONE", "1h", None, &[], None, now)?;
            repo::candles_store(conn, "YAHOO", "SOME", "1h", None, &[candle], None, now)
        })
        .await
        .unwrap();
        let exchange = |symbol: &str| SourceRow {
            source: "YAHOO".into(),
            symbol: symbol.into(),
            exch_code: None,
            label: symbol.into(),
            currency: None,
            rank: 0,
        };

        let found = market
            .first_with_candles(vec![exchange("NONE"), exchange("SOME")], Interval::H1)
            .await
            .unwrap();
        assert_eq!(found, Some(exchange("SOME")));
        let found = market
            .first_with_candles(vec![exchange("NONE")], Interval::H1)
            .await
            .unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn replaces_the_whole_day_of_a_new_daily_candle() {
        let afternoon = day(11, 30, 1.0).t + 6 * 3600;
        assert!(replaced_from(Interval::D1, afternoon) <= day(11, 30, 1.0).t);
        assert_eq!(replaced_from(Interval::M5, afternoon), afternoon);
    }
}
