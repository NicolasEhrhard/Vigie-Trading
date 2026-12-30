//! The prices of what is held at a broker that gives none (PLAN-11 D6): a loop of its own, which
//! needs no session with any broker. The closes come from Yahoo, in euros, and stay apart from
//! those of Trade Republic.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use tokio::sync::Notify;
use tokio::time::{sleep, Instant};

use super::{check_alerts, paris_day, Done, Emit, Event, LivePrice, PriceBoard, PriceUpdate};
use crate::db::quotes::{self, Insured, Kept, Wanted};
use crate::db::{repo, Db};
use crate::domain::insurance as figures;
use crate::error::{AppError, ErrorLog};
use crate::market::candles::Interval;
use crate::market::yahoo::Failure;
use crate::market::{Market, YAHOO};
use crate::xtb::matching::yahoo_symbol;

/// How often the prices are read again, while the window is visible.
const EVERY: Duration = Duration::from_secs(300);
/// How often the visibility of the window is looked at.
const LOOK: Duration = Duration::from_secs(15);
const DAY: i64 = 86_400;
/// What is searched in vain, or completed only once in a while, waits this long.
const RETRY_SECS: i64 = 6 * 3600;
/// Read again with each price: the last closes may have been provisional.
const OVERLAP_DAYS: i64 = 7;
/// A place whose last close is older than this no longer quotes the instrument.
const STALE_DAYS: i64 = 10;
/// History read for what is only watched.
const WATCHED_DAYS: i64 = 30;
/// A close this far from the price paid the same day is not that of the instrument.
const SAME_PRICE: std::ops::RangeInclusive<f64> = 0.7..=1.43;
/// The places quoted in euros, by the end of their symbol at Yahoo.
const IN_EUROS: [&str; 8] = [".PA", ".DE", ".AS", ".MI", ".BR", ".MC", ".LS", ".F"];

#[derive(Clone)]
pub struct Quotes {
    pub db: Db,
    pub errors: ErrorLog,
    pub market: Arc<Market>,
    pub prices: PriceBoard,
    pub emit: Emit,
    /// Asked to turn now: accounts, a list or an alert changed.
    pub wake: Arc<Notify>,
}

/// A place to try. The symbol made from the one of the broker was not checked with the ISIN: it
/// serves only when its closes are those the person paid.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    symbol: String,
    checked: bool,
}

/// What came of the search of a place.
#[derive(Debug, PartialEq)]
enum Choice {
    Found,
    /// No place quotes the instrument: searched again only after a while.
    Nowhere,
    /// A service did not answer: searched again at the next turn.
    Later,
}

/// The closes of a place, in euros.
struct Read {
    currency: String,
    closes: Vec<(NaiveDate, f64)>,
}

/// Runs for as long as the application. The first turn does not wait for the window.
pub async fn run(quotes: Quotes, visible: impl Fn() -> bool) {
    let mut tried: HashMap<(String, &'static str), i64> = HashMap::new();
    loop {
        if let Err(error) = quotes.turn(&mut tried).await {
            quotes
                .errors
                .record_error("APP", "quotes", &error.to_string())
                .await;
        }
        let done = Instant::now();
        loop {
            tokio::select! {
                _ = quotes.wake.notified() => break,
                _ = sleep(LOOK) => {
                    if done.elapsed() >= EVERY && visible() {
                        break;
                    }
                }
            }
        }
    }
}

/// The American exchange where the broker trades the instrument, when its ISIN confirms it. The
/// places in euros of an American share trade little: some days, no price comes from them.
fn american(codes: &[String], sources: &[repo::SourceRow]) -> Option<String> {
    codes
        .iter()
        .filter(|code| code.ends_with(".US"))
        .filter_map(|code| yahoo_symbol(code))
        .find(|symbol| {
            sources
                .iter()
                .any(|source| source.source == YAHOO && source.symbol == *symbol)
        })
}

/// The places of an instrument in the order they are tried: the American exchange of the broker,
/// then those in euros, and among them the one the broker names.
fn places(codes: &[String], sources: &[repo::SourceRow]) -> Vec<Place> {
    let mut all: Vec<Place> = codes
        .iter()
        .filter_map(|code| yahoo_symbol(code))
        .map(|symbol| Place {
            checked: sources.iter().any(|source| source.symbol == symbol),
            symbol,
        })
        .collect();
    for source in sources.iter().filter(|source| source.source == YAHOO) {
        if !all.iter().any(|place| place.symbol == source.symbol) {
            all.push(Place {
                symbol: source.symbol.clone(),
                checked: true,
            });
        }
    }
    // Stable: the order is kept inside each group.
    let american = american(codes, sources);
    all.sort_by_key(|place| {
        (
            american.as_ref() != Some(&place.symbol),
            !IN_EUROS.iter().any(|end| place.symbol.ends_with(end)),
        )
    });
    all
}

/// The currency of a quotation and what one unit of it is worth: London quotes in pence.
fn unit(currency: &str) -> (String, f64) {
    match currency {
        "GBp" | "GBX" => ("GBP".to_owned(), 0.01),
        "ZAc" => ("ZAR".to_owned(), 0.01),
        "ILA" => ("ILS".to_owned(), 0.01),
        other => (other.to_owned(), 1.0),
    }
}

/// In euros, at the rate of the day, or the last one published before it. A day without any is
/// left out.
fn in_euros(
    closes: Vec<(NaiveDate, f64)>,
    worth: f64,
    rates: &BTreeMap<NaiveDate, f64>,
) -> Vec<(NaiveDate, f64)> {
    closes
        .into_iter()
        .filter_map(|(day, close)| {
            let rate = crate::domain::closes::close_at(rates, day)?;
            Some((day, close * worth / rate))
        })
        .collect()
}

/// Whether the closes are those of what was bought and sold: half the trades at least are near
/// the close of their day. `None` without a day to compare.
fn agrees(trades: &[(i64, f64)], closes: &[(NaiveDate, f64)]) -> Option<bool> {
    let by_day: BTreeMap<NaiveDate, f64> = closes.iter().copied().collect();
    let compared: Vec<bool> = trades
        .iter()
        .filter_map(|(ts, paid)| {
            let close = by_day.get(&paris_day(*ts)?)?;
            Some(SAME_PRICE.contains(&(close / paid)))
        })
        .collect();
    let near = compared.iter().filter(|near| **near).count();
    (!compared.is_empty()).then_some(near * 2 >= compared.len())
}

/// The days the closes are needed for.
fn period(wanted: &Wanted, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let days = chrono::Duration::days;
    if let Some(insured) = &wanted.insured {
        return (insured.since, today);
    }
    let first = wanted.trades.first().and_then(|(ts, _)| paris_day(*ts));
    let last = wanted.trades.last().and_then(|(ts, _)| paris_day(*ts));
    (
        first.map_or(today - days(WATCHED_DAYS), |day| day - days(OVERLAP_DAYS)),
        if wanted.followed {
            today
        } else {
            last.unwrap_or(today)
        },
    )
}

/// Whether closes from `first` to `last` are enough for the period.
fn covers(first: NaiveDate, last: NaiveDate, period: (NaiveDate, NaiveDate)) -> (bool, bool) {
    (
        (first - period.0).num_days() <= OVERLAP_DAYS + STALE_DAYS,
        (period.1 - last).num_days() <= STALE_DAYS,
    )
}

/// The last price and the close before it.
pub(crate) fn latest(closes: &BTreeMap<NaiveDate, f64>) -> Option<LivePrice> {
    let mut last = closes.iter().next_back().into_iter();
    let (day, price) = last.next()?;
    let before = closes.range(..*day).next_back();
    Some(LivePrice {
        price: *price,
        previous_close: before.map_or(0.0, |(_, close)| *close),
        day: Some(*day),
    })
}

impl Quotes {
    async fn turn(&self, tried: &mut HashMap<(String, &'static str), i64>) -> Result<(), AppError> {
        let now = Utc::now().timestamp();
        let wanted = self.db.call(|conn| quotes::wanted(conn)).await?;
        self.prices
            .keep_market(|isin| wanted.iter().any(|line| line.followed && line.isin == isin));
        if wanted.is_empty() {
            return Ok(());
        }
        let isins: Vec<String> = wanted.iter().map(|line| line.isin.clone()).collect();
        // Without an answer, the symbol of the broker may still do.
        let _ = self.market.resolve(&isins).await;

        // What is followed first: it is what the screens show.
        let mut news = false;
        for line in wanted
            .iter()
            .filter(|line| line.followed && line.insured.is_none())
        {
            news |= self.follow(line, now, tried).await?;
        }
        if news {
            (self.emit)(Event::Done(Done::Closes));
        }
        let mut news = false;
        for line in &wanted {
            if let Some(insured) = &line.insured {
                news |= self.follow_insured(line, insured, now, tried).await?;
            }
        }
        if news {
            // What the contracts are worth is a figure of their connection.
            (self.emit)(Event::ConnectionsChanged);
        }
        let mut news = false;
        for line in wanted.iter().filter(|line| !line.followed) {
            let kept = self.kept(&line.isin).await?;
            if !self.complete(line, &kept) && due(tried, &line.isin, "past", now) {
                match self.choose(line).await? {
                    Choice::Found => news = true,
                    Choice::Nowhere => {}
                    Choice::Later => forget(tried, &line.isin, "past"),
                }
            }
        }
        if news {
            (self.emit)(Event::Done(Done::Closes));
        }
        self.sheets(&wanted, now, tried).await
    }

    async fn kept(&self, isin: &str) -> Result<Option<Kept>, AppError> {
        let isin = isin.to_owned();
        self.db.call(move |conn| quotes::kept(conn, &isin)).await
    }

    fn complete(&self, line: &Wanted, kept: &Option<Kept>) -> bool {
        let today = crate::commands::today();
        kept.as_ref()
            .is_some_and(|kept| covers(kept.first, kept.last, period(line, today)) == (true, true))
    }

    /// Reads the price of an instrument. Returns whether its closes changed for more than today.
    async fn follow(
        &self,
        line: &Wanted,
        now: i64,
        tried: &mut HashMap<(String, &'static str), i64>,
    ) -> Result<bool, AppError> {
        let kept = self.kept(&line.isin).await?;
        let complete = self.complete(line, &kept);
        let mut changed = false;
        let mut answered = false;
        // Its history is missing, too short, no longer goes on, or comes from another place than the
        // American exchange of the broker: a place is chosen again.
        let isin = line.isin.clone();
        let sources = self.db.call(move |conn| repo::sources(conn, &isin)).await?;
        let elsewhere = american(&line.codes, &sources).is_some_and(|symbol| {
            kept.as_ref()
                .is_some_and(|kept| kept.place.split('|').next() != Some(symbol.as_str()))
        });
        if (!complete || elsewhere) && due(tried, &line.isin, "place", now) {
            let choice = self.choose(line).await?;
            answered = choice == Choice::Found;
            changed = answered;
            if choice == Choice::Later {
                forget(tried, &line.isin, "place");
            }
        }
        if !answered {
            if let Some(kept) = &kept {
                let symbol = kept.place.split('|').next().unwrap_or_default();
                let from = kept.last - chrono::Duration::days(OVERLAP_DAYS);
                if let Ok(read) = self.read(symbol, from).await {
                    answered = !read.closes.is_empty();
                    changed = read.closes.iter().any(|(day, _)| *day > kept.last);
                    self.save(&line.isin, symbol, read).await?;
                }
            }
        }
        let closes = self.closes(&line.isin).await?;
        match latest(&closes).filter(|_| answered) {
            Some(live) => {
                if self.prices.update_market(&line.isin, live) {
                    (self.emit)(Event::Prices(vec![PriceUpdate {
                        isin: line.isin.clone(),
                        price: live.price,
                        day_change_pct: live.day_change_pct(),
                        market: true,
                        session: live.day.filter(|day| *day < crate::commands::today()),
                    }]));
                    // The prices in real time judge the alerts when there are some.
                    if self.prices.get(&line.isin).is_none() {
                        check_alerts(&self.db, &self.errors, &self.emit, &line.isin, live).await;
                    }
                }
            }
            // The last close kept stands in, and says it is one.
            None => self.prices.keep_market(|isin| isin != line.isin),
        }
        Ok(changed)
    }

    /// Reads the closes of what a contract of insurance holds, that of the day in progress
    /// included. It has no alert and no sheet. Returns whether that close changed.
    async fn follow_insured(
        &self,
        line: &Wanted,
        insured: &Insured,
        now: i64,
        tried: &mut HashMap<(String, &'static str), i64>,
    ) -> Result<bool, AppError> {
        let before = self.closes(&line.isin).await?;
        let mut kept = self.kept(&line.isin).await?;
        if let Some(known) = &kept {
            let symbol = known.place.split('|').next().unwrap_or_default();
            let from = known.last - chrono::Duration::days(OVERLAP_DAYS);
            if let Ok(read) = self.read(symbol, from).await {
                self.save(&line.isin, symbol, read).await?;
                kept = self.kept(&line.isin).await?;
            }
        }
        // A place that no longer says what the statement says is not the right one.
        let good = self.complete(line, &kept)
            && figures::agrees(&insured.units, &self.closes(&line.isin).await?);
        if !good
            && due(tried, &line.isin, "place", now)
            && self.choose(line).await? == Choice::Later
        {
            forget(tried, &line.isin, "place");
        }
        let after = self.closes(&line.isin).await?;
        Ok(before.len() != after.len() || before.last_key_value() != after.last_key_value())
    }

    async fn closes(&self, isin: &str) -> Result<BTreeMap<NaiveDate, f64>, AppError> {
        let isin = isin.to_owned();
        self.db.call(move |conn| quotes::closes(conn, &isin)).await
    }

    /// Finds the place that quotes an instrument over the days wanted, and keeps its closes.
    async fn choose(&self, line: &Wanted) -> Result<Choice, AppError> {
        let isin = line.isin.clone();
        let sources = self.db.call(move |conn| repo::sources(conn, &isin)).await?;
        let period = period(line, crate::commands::today());
        let mut second: Option<(String, Read)> = None;
        let mut places = places(&line.codes, &sources);
        if line.insured.is_some() && sources.is_empty() {
            // A fund that no exchange lists has no other way to be found.
            match self.market.yahoo_symbols(&line.isin).await {
                Ok(symbols) => places.extend(symbols.into_iter().map(|symbol| Place {
                    symbol,
                    checked: false,
                })),
                Err(Failure::Refused(_)) => {}
                Err(Failure::Unavailable(_)) => return Ok(Choice::Later),
            }
        }
        for place in places {
            let read = match self.read(&place.symbol, period.0).await {
                Ok(read) => read,
                Err(Failure::Refused(_)) => continue,
                // Nothing can be concluded: the closes kept stay.
                Err(Failure::Unavailable(_)) => return Ok(Choice::Later),
            };
            let (Some((first, _)), Some((last, _))) = (read.closes.first(), read.closes.last())
            else {
                continue;
            };
            let same = match &line.insured {
                // Without a close on the day of the statement, nothing says it is the fund.
                Some(insured) => {
                    let closes = read.closes.iter().copied().collect();
                    Some(figures::agrees(&insured.units, &closes))
                }
                None => agrees(&line.trades, &read.closes),
            };
            if same == Some(false) || (same.is_none() && !place.checked) {
                tracing::info!("a place quotes another price than the one paid: left out");
                continue;
            }
            match covers(*first, *last, period) {
                (true, true) => {
                    self.save(&line.isin, &place.symbol, read).await?;
                    return Ok(Choice::Found);
                }
                (_, true) if second.is_none() => second = Some((place.symbol, read)),
                _ => {}
            }
        }
        // Better a short history than none.
        let Some((symbol, read)) = second else {
            return Ok(Choice::Nowhere);
        };
        self.save(&line.isin, &symbol, read).await?;
        Ok(Choice::Found)
    }

    async fn save(&self, isin: &str, symbol: &str, read: Read) -> Result<(), AppError> {
        if read.closes.is_empty() {
            return Ok(());
        }
        let place = format!("{symbol}|{}", read.currency);
        let isin = isin.to_owned();
        self.db
            .call(move |conn| quotes::save(conn, &isin, &place, &read.closes))
            .await
    }

    /// The closes of a place since `from`, in euros, as they were quoted that day.
    async fn read(&self, symbol: &str, from: NaiveDate) -> Result<Read, Failure> {
        let now = Utc::now().timestamp();
        let start = from.and_time(chrono::NaiveTime::MIN).and_utc().timestamp();
        let history = self.market.yahoo_daily(symbol, start, now).await?;
        // Without the currency, no amount can be told.
        let quoted = history
            .currency
            .clone()
            .ok_or_else(|| Failure::Refused(format!("{symbol} : devise inconnue")))?;
        // One close a day: the last price replaces that of the candle in progress.
        let closes: BTreeMap<NaiveDate, f64> = history
            .as_quoted()
            .into_iter()
            .filter_map(|(t, close)| Some((paris_day(t)?, close)))
            .filter(|(_, close)| *close > 0.0)
            .collect();
        let closes: Vec<(NaiveDate, f64)> = closes.into_iter().collect();
        let (currency, worth) = unit(&quoted);
        let closes = if currency == "EUR" {
            closes
        } else {
            let rates = self
                .market
                .ecb_rates(&currency, from)
                .await
                .map_err(|error| Failure::Unavailable(error.to_string()))?;
            in_euros(closes, worth, &rates)
        };
        Ok(Read {
            currency: quoted,
            closes,
        })
    }

    /// The candles of the charts and the results, that the session of a broker would read.
    async fn sheets(
        &self,
        wanted: &[Wanted],
        now: i64,
        tried: &mut HashMap<(String, &'static str), i64>,
    ) -> Result<(), AppError> {
        for line in wanted
            .iter()
            .filter(|line| line.followed && line.insured.is_none())
        {
            if !due(tried, &line.isin, "sheet", now) {
                continue;
            }
            let isin = line.isin.clone();
            let main = self.db.call(move |conn| repo::sources(conn, &isin)).await?;
            if let Some(main) = main.first() {
                // A failure is recorded by the call itself; the others go on.
                let _ = self
                    .market
                    .refresh(&main.source, &main.symbol, Interval::D1, false)
                    .await;
            }
            if self.market.update_fundamentals(&line.isin).await? {
                (self.emit)(Event::EventsUpdated(line.isin.clone()));
            }
        }
        Ok(())
    }
}

/// Whether this was not tried lately; it then counts as tried now.
fn due(
    tried: &mut HashMap<(String, &'static str), i64>,
    isin: &str,
    what: &'static str,
    now: i64,
) -> bool {
    let key = (isin.to_owned(), what);
    if tried.get(&key).is_some_and(|at| now - at < RETRY_SECS) {
        return false;
    }
    tried.insert(key, now);
    true
}

fn forget(tried: &mut HashMap<(String, &'static str), i64>, isin: &str, what: &'static str) {
    tried.remove(&(isin.to_owned(), what));
}

/// Prices of an instrument through the day, in euros: `(unix seconds, price)`, oldest first.
pub async fn day_series(db: &Db, market: &Market, isin: &str) -> Result<Vec<(i64, f64)>, AppError> {
    let key = isin.to_owned();
    let Some(kept) = db.call(move |conn| quotes::kept(conn, &key)).await? else {
        return Ok(Vec::new());
    };
    let Some((symbol, quoted)) = kept.place.split_once('|') else {
        return Ok(Vec::new());
    };
    market.refresh(YAHOO, symbol, Interval::M15, false).await?;
    let (currency, worth) = unit(quoted);
    let today = crate::commands::today();
    let rate = if currency == "EUR" {
        Some(1.0)
    } else {
        let rates = market.ecb_rates(&currency, today).await?;
        crate::domain::closes::close_at(&rates, today)
    };
    let Some(rate) = rate else {
        return Ok(Vec::new());
    };
    let since = Utc::now().timestamp() - DAY;
    Ok(market
        .cached(YAHOO, symbol, Interval::M15)
        .await?
        .into_iter()
        .filter(|candle| candle.t > since)
        // A candle tells the price at its end.
        .map(|candle| (candle.t + 900, candle.c * worth / rate))
        .collect())
}

#[cfg(test)]
mod tests;
