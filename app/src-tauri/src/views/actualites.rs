//! The Actualités view: press headlines on the held instruments and on the markets.
//!
//! Nothing is asked to Google News until the user has turned the headlines on. The screen
//! always shows what is kept at once; what is old is asked again behind.

use std::collections::{HashMap, HashSet};
use std::sync::PoisonError;
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::time::sleep;

use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::error::AppError;
use crate::events;
use crate::market::google_news::{self, Headline};
use crate::state::AppState;

/// Setting that holds '1' once the user has turned the headlines on.
const ENABLED: &str = "news.enabled";
const MAX_AGE: i64 = 3600;
/// A search that failed is not repeated before this, unless the user asks.
const RETRY_AFTER: i64 = 300;
const KEPT_SINCE: i64 = 7 * 86_400;
const PER_INSTRUMENT: usize = 10;
const PER_THEME: usize = 12;
const PAUSE: Duration = Duration::from_millis(500);
/// With fewer headlines than this, the wider search is made too.
const ENOUGH: usize = 3;

/// Key of a theme, name shown, and what is searched.
const THEMES: [(&str, &str, &str); 4] = [
    ("market:paris", "Paris", "\"CAC 40\" when:2d"),
    (
        "market:wallstreet",
        "Wall Street",
        "\"Wall Street\" bourse when:2d",
    ),
    (
        "market:banques",
        "Banques centrales",
        "(BCE OR Fed) \"taux directeurs\" when:7d",
    ),
    ("market:crypto", "Crypto", "bitcoin cours crypto when:2d"),
];

/// What one search is for.
#[derive(Debug, Clone)]
struct Wanted {
    key: String,
    query: String,
    /// A wider search, made when the first one finds too little.
    wider: Option<String>,
    /// The headlines must speak of it; `None` for a theme.
    name: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Followed {
    isin: String,
    name: String,
    crypto: bool,
}

fn instrument_search(followed: &Followed) -> Wanted {
    let name = google_news::press_name(&followed.name);
    let subject = if followed.crypto { "crypto" } else { "bourse" };
    let quoted = format!("\"{}\"", name.replace('"', " "));
    Wanted {
        key: followed.isin.clone(),
        query: format!("{quoted} {subject} when:7d"),
        // Google sometimes answers nothing to one wording and plenty to another.
        wider: Some(format!("{quoted} when:7d")),
        name: Some(name),
    }
}

fn followed(conn: &rusqlite::Connection, isin: &str) -> Result<Option<Followed>, AppError> {
    Ok(repo::instrument_get(conn, isin)?
        // The name of a fund is not something the press writes about.
        .filter(|row| row.kind == "STOCK" || row.kind == "CRYPTO")
        .map(|row| Followed {
            isin: isin.to_owned(),
            crypto: row.kind == "CRYPTO",
            name: row.name,
        }))
}

/// The held stocks and cryptos, once each, and how many held funds are left out.
fn held_followed(
    conn: &rusqlite::Connection,
    whose: &Whose,
) -> Result<(Vec<Followed>, usize), AppError> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    let mut left_out = 0;
    for row in repo::held(conn, whose)? {
        if !seen.insert(row.isin.clone()) {
            continue;
        }
        match followed(conn, &row.isin)? {
            Some(instrument) => kept.push(instrument),
            None => left_out += 1,
        }
    }
    Ok((kept, left_out))
}

pub(crate) fn enabled(conn: &rusqlite::Connection) -> Result<bool, AppError> {
    Ok(repo::setting_get(conn, ENABLED)?.as_deref() == Some("1"))
}

fn kept_headlines(
    conn: &rusqlite::Connection,
    key: &str,
) -> Result<Option<(Vec<Headline>, i64)>, AppError> {
    Ok(repo::news_feed_get(conn, key)?
        .map(|(json, at)| (serde_json::from_str(&json).unwrap_or_default(), at)))
}

/// The searches whose answer is missing or old, and that were not tried a moment ago.
fn due(
    wanted: Vec<Wanted>,
    fetched: &HashMap<String, i64>,
    tried: &HashMap<String, i64>,
    now: i64,
    forced: bool,
) -> Vec<Wanted> {
    wanted
        .into_iter()
        .filter(|search| {
            forced
                || (fetched.get(&search.key).is_none_or(|at| now - at > MAX_AGE)
                    && tried
                        .get(&search.key)
                        .is_none_or(|at| now - at > RETRY_AFTER))
        })
        .collect()
}

/// Asks in the background for what is due; tells the screen when done. Returns whether a
/// request is in progress.
async fn refresh(app: &AppHandle, state: &AppState, wanted: Vec<Wanted>, forced: bool) -> bool {
    let keys: Vec<String> = wanted.iter().map(|search| search.key.clone()).collect();
    let fetched = state
        .db
        .call(move |conn| {
            let mut ages = HashMap::new();
            for key in keys {
                if let Some((_, at)) = repo::news_feed_get(conn, &key)? {
                    ages.insert(key, at);
                }
            }
            Ok(ages)
        })
        .await
        .unwrap_or_default();
    let now = Utc::now().timestamp();
    let searches = {
        let mut news = state.news.lock().unwrap_or_else(PoisonError::into_inner);
        let mut searches = due(wanted, &fetched, &news.tried, now, forced);
        searches.retain(|search| !news.running.contains(&search.key));
        for search in &searches {
            news.tried.insert(search.key.clone(), now);
            news.running.insert(search.key.clone());
        }
        if searches.is_empty() {
            return !news.running.is_empty();
        }
        searches
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut pending = searches.into_iter();
        for search in pending.by_ref() {
            let key = search.key.clone();
            // Turned off meanwhile: nothing more is sent.
            if !state.db.call(|conn| enabled(conn)).await.unwrap_or(false) {
                state
                    .news
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .running
                    .remove(&key);
                continue;
            }
            // A failure is recorded by the request.
            let answer = ask(&state, &search).await;
            let failed = answer.is_err();
            if let Ok(found) = answer {
                save(&state.db, search, found).await;
            }
            state
                .news
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .running
                .remove(&key);
            events::news_updated(&app, key);
            // The others would most likely fail the same way.
            if failed {
                break;
            }
            sleep(PAUSE).await;
        }
        let abandoned: Vec<String> = pending.map(|search| search.key).collect();
        if !abandoned.is_empty() {
            let mut news = state.news.lock().unwrap_or_else(PoisonError::into_inner);
            for key in &abandoned {
                news.running.remove(key);
            }
            drop(news);
            for key in abandoned {
                events::news_updated(&app, key);
            }
        }
    });
    true
}

/// The headlines of a search that speak of its subject.
async fn ask(state: &AppState, search: &Wanted) -> Result<Vec<Headline>, AppError> {
    let mut found = state.market.headlines(&search.query).await?;
    keep_named(&mut found, search);
    if let Some(wider) = search.wider.as_ref().filter(|_| found.len() < ENOUGH) {
        sleep(PAUSE).await;
        found.extend(state.market.headlines(wider).await?);
        keep_named(&mut found, search);
    }
    Ok(found)
}

fn keep_named(found: &mut Vec<Headline>, search: &Wanted) {
    if let Some(name) = &search.name {
        found.retain(|headline| google_news::mentions(&headline.title, name));
    }
}

async fn save(db: &Db, search: Wanted, mut found: Vec<Headline>) {
    let now = Utc::now().timestamp();
    keep_named(&mut found, &search);
    let count = if search.name.is_some() {
        PER_INSTRUMENT
    } else {
        PER_THEME
    };
    let kept = google_news::select(found, now - KEPT_SINCE, count);
    let Ok(json) = serde_json::to_string(&kept) else {
        return;
    };
    let written = db
        .call(move |conn| repo::news_feed_save(conn, &search.key, &json, now))
        .await;
    if let Err(error) = written {
        tracing::warn!(%error, "could not keep the headlines");
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionNews {
    #[serde(flatten)]
    headline: Headline,
    isin: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    day_change_pct: Option<f64>,
}

#[derive(Serialize)]
pub struct MarketNews {
    #[serde(flatten)]
    headline: Headline,
    theme: &'static str,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NewsFeed {
    enabled: bool,
    refreshing: bool,
    /// The oldest of the answers shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<i64>,
    positions: Vec<PositionNews>,
    market: Vec<MarketNews>,
    /// Held instruments searched, and held funds that are not.
    followed: usize,
    left_out: usize,
}

/// Everything kept, most recent first.
fn read_feed(conn: &rusqlite::Connection, whose: &Whose) -> Result<NewsFeed, AppError> {
    let (instruments, left_out) = held_followed(conn, whose)?;
    let mut feed = NewsFeed {
        enabled: true,
        followed: instruments.len(),
        left_out,
        ..NewsFeed::default()
    };
    let mut oldest: Option<i64> = None;
    let mut age = |at: i64| oldest = Some(oldest.map_or(at, |known| known.min(at)));
    for instrument in instruments {
        let Some((headlines, at)) = kept_headlines(conn, &instrument.isin)? else {
            continue;
        };
        age(at);
        feed.positions
            .extend(headlines.into_iter().map(|headline| PositionNews {
                headline,
                isin: instrument.isin.clone(),
                name: instrument.name.clone(),
                day_change_pct: None,
            }));
    }
    for (key, theme, _) in THEMES {
        let Some((headlines, at)) = kept_headlines(conn, key)? else {
            continue;
        };
        age(at);
        feed.market.extend(
            headlines
                .into_iter()
                .map(|headline| MarketNews { headline, theme }),
        );
    }
    feed.updated_at = oldest;
    feed.positions
        .sort_by_key(|item| std::cmp::Reverse(item.headline.ts));
    feed.market
        .sort_by_key(|item| std::cmp::Reverse(item.headline.ts));
    // The same article may answer two themes.
    let mut seen = HashSet::new();
    feed.market
        .retain(|item| seen.insert(item.headline.title.clone()));
    Ok(feed)
}

fn all_searches(instruments: &[Followed]) -> Vec<Wanted> {
    let themes = THEMES.iter().map(|(key, _, query)| Wanted {
        key: (*key).to_owned(),
        query: (*query).to_owned(),
        wider: None,
        name: None,
    });
    instruments
        .iter()
        .map(instrument_search)
        .chain(themes)
        .collect()
}

/// What is kept; asks again for what is old, or for everything when `force` is set.
#[tauri::command]
pub async fn news_feed(
    app: AppHandle,
    state: State<'_, AppState>,
    connection: String,
    force: bool,
) -> Result<NewsFeed, AppError> {
    let whose = Whose::Of(connection);
    let read = state
        .db
        .call(move |conn| {
            if !enabled(conn)? {
                return Ok(None);
            }
            Ok(Some((
                read_feed(conn, &whose)?,
                held_followed(conn, &whose)?.0,
            )))
        })
        .await?;
    let Some((mut feed, instruments)) = read else {
        return Ok(NewsFeed::default());
    };
    feed.refreshing = refresh(&app, &state, all_searches(&instruments), force).await;
    for item in &mut feed.positions {
        item.day_change_pct = state
            .prices
            .get(&item.isin)
            .and_then(|live| live.day_change_pct());
    }
    Ok(feed)
}

/// The headlines of one stock or crypto for its sheet; `None` when they are turned off or
/// when it is not one the press is searched for.
pub(crate) async fn instrument_headlines(
    app: &AppHandle,
    state: &AppState,
    isin: &str,
) -> Result<Option<Vec<Headline>>, AppError> {
    let key = isin.to_owned();
    let read = state
        .db
        .call(move |conn| {
            if !enabled(conn)? {
                return Ok(None);
            }
            let Some(instrument) = followed(conn, &key)? else {
                return Ok(None);
            };
            let kept = kept_headlines(conn, &key)?.map(|(headlines, _)| headlines);
            Ok(Some((instrument, kept.unwrap_or_default())))
        })
        .await?;
    let Some((instrument, headlines)) = read else {
        return Ok(None);
    };
    refresh(app, state, vec![instrument_search(&instrument)], false).await;
    Ok(Some(headlines))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(key: &str) -> Wanted {
        Wanted {
            key: key.into(),
            query: String::new(),
            wider: None,
            name: None,
        }
    }

    #[test]
    fn searches_a_company_by_the_name_the_press_uses() {
        let wanted = instrument_search(&Followed {
            isin: "US02079K3059".into(),
            name: "Alphabet (A)".into(),
            crypto: false,
        });
        assert_eq!(wanted.query, "\"Alphabet\" bourse when:7d");
        assert_eq!(wanted.wider.as_deref(), Some("\"Alphabet\" when:7d"));
        assert_eq!(wanted.name.as_deref(), Some("Alphabet"));
    }

    #[test]
    fn asks_again_only_for_what_is_old_and_not_just_tried() {
        let wanted = vec![
            search("new"),
            search("fresh"),
            search("old"),
            search("failed"),
        ];
        let fetched = HashMap::from([("fresh".to_owned(), 9_900), ("old".to_owned(), 1_000)]);
        let tried = HashMap::from([("failed".to_owned(), 9_900)]);
        let keys = |list: Vec<Wanted>| list.into_iter().map(|s| s.key).collect::<Vec<_>>();
        assert_eq!(
            keys(due(wanted.clone(), &fetched, &tried, 10_000, false)),
            ["new", "old"]
        );
        assert_eq!(keys(due(wanted, &fetched, &tried, 10_000, true)).len(), 4);
    }

    #[tokio::test]
    async fn keeps_only_the_headlines_that_name_the_company() {
        let db = Db::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        let headline = |title: &str| Headline {
            ts: now,
            title: title.into(),
            source: None,
            url: "https://example.com".into(),
        };
        let wanted = instrument_search(&Followed {
            isin: "FR0000121014".into(),
            name: "LVMH".into(),
            crypto: false,
        });
        save(
            &db,
            wanted,
            vec![headline("LVMH recule"), headline("Hermès progresse")],
        )
        .await;
        let kept = db
            .call(|conn| kept_headlines(conn, "FR0000121014"))
            .await
            .unwrap()
            .unwrap()
            .0;
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "LVMH recule");
    }
}
