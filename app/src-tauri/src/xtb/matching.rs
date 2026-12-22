//! From the symbol of XTB to the ISIN (PLAN-11 D4). The file gives no ISIN: Vigie proposes one,
//! the user confirms, and nothing is ever chosen in silence.
//!
//! A proposal is an ISIN that OpenFIGI (or a source already checked) lists under the same symbol
//! on the same exchange. A name that looks alike is only a suggestion.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use futures_util::{stream, StreamExt};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::broker::catalogue;
use crate::broker::model::{InstrumentRef, Nature};
use crate::db::{repo, Db};
use crate::domain::classify::Kind;
use crate::error::AppError;
use crate::market::openfigi::{Listing, Mapping, BATCH_SIZE};

use super::workbook::invalid;
use super::Statement;

/// Exchanges of OpenFIGI by suffix of XTB. Germany has two: the funds are only listed under `GR`.
const EXCHANGES: [(&str, &[&str]); 13] = [
    ("US", &["US"]),
    ("DE", &["GY", "GR"]),
    ("FR", &["FP"]),
    ("UK", &["LN"]),
    ("NL", &["NA"]),
    ("IT", &["IM"]),
    ("ES", &["SM"]),
    ("BE", &["BB"]),
    ("CH", &["SW"]),
    ("PT", &["PL"]),
    ("PL", &["PW"]),
    ("DK", &["DC"]),
    ("SE", &["SS"]),
];

/// Exchanges of TradingView by suffix of XTB, with the country where one name covers several.
const TRADINGVIEW_EXCHANGES: [(&str, &[&str], Option<&str>); 13] = [
    ("US", &["NASDAQ", "NYSE", "AMEX", "OTC"], None),
    ("DE", &["XETR"], None),
    ("FR", &["EURONEXT"], Some("FR")),
    ("UK", &["LSE"], None),
    ("NL", &["EURONEXT"], Some("NL")),
    ("IT", &["MIL"], None),
    ("ES", &["BME"], None),
    ("BE", &["EURONEXT"], Some("BE")),
    ("CH", &["SIX"], None),
    ("PT", &["EURONEXT"], Some("PT")),
    ("PL", &["GPW"], None),
    ("DK", &["OMXCOP"], None),
    ("SE", &["OMXSTO"], None),
];

/// Whether a listing of TradingView is `text` on the exchange of the symbol of XTB.
pub fn listed_as(code: &str, text: &str, symbol: &str, exchange: &str, country: &str) -> bool {
    let Some((_, suffix)) = code.rsplit_once('.') else {
        return false;
    };
    plain(symbol) == plain(text)
        && TRADINGVIEW_EXCHANGES
            .iter()
            .any(|(known, exchanges, only)| {
                *known == suffix
                    && exchanges.contains(&exchange)
                    && only.is_none_or(|only| only == country)
            })
}

/// The symbol of Yahoo for one of XTB, `AIR.FR`: the exchanges end their symbols otherwise. The
/// ISIN was not looked at.
pub fn yahoo_symbol(code: &str) -> Option<String> {
    let (ticker, place) = code.rsplit_once('.')?;
    let end = match place {
        "US" => "",
        "FR" => ".PA",
        "DE" => ".DE",
        "UK" => ".L",
        "NL" => ".AS",
        "IT" => ".MI",
        "ES" => ".MC",
        "BE" => ".BR",
        "CH" => ".SW",
        "PT" => ".LS",
        "PL" => ".WA",
        "DK" => ".CO",
        "SE" => ".ST",
        _ => return None,
    };
    (!ticker.is_empty()).then(|| format!("{}{end}", ticker.replace(['.', '/', ' '], "-")))
}

/// Results of a search kept: by symbol the right one comes first, by name it may come later.
const BY_SYMBOL: usize = 3;
const BY_NAME: usize = 5;
const SEARCHES_AT_ONCE: usize = 4;

/// An instrument of the file to associate.
#[derive(Debug, Clone, PartialEq)]
pub struct Title {
    pub code: String,
    pub name: String,
    pub nature: Nature,
    /// Still held: these come first on the screen.
    pub held: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub isin: String,
    pub name: String,
}

/// What Vigie knows of the ISIN of a title.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Match {
    /// Confirmed at an earlier import.
    Known { candidate: Candidate },
    /// One instrument alone has this symbol on this exchange: to confirm.
    Proposed { candidate: Candidate },
    /// Several, or none that could be checked: the user chooses or types the ISIN.
    ToChoose { candidates: Vec<Candidate> },
}

/// What a check of an ISIN says of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "verdict", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    /// Listed under the symbol of XTB, on its exchange.
    Matches { name: String },
    /// It exists, under another symbol or elsewhere. XTB does rename some symbols: only the user
    /// can say, seeing the name.
    Differs { name: String, symbols: Vec<String> },
    /// OpenFIGI does not know it (an instrument delisted long ago, or a mistake).
    Unknown,
}

/// The choice of the user for a title.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub code: String,
    pub isin: String,
    /// The name of the candidate, when there was one.
    #[serde(default)]
    pub name: Option<String>,
}

/// Whether `text` is an ISIN whose check digit is right (ISO 6166).
pub fn is_isin(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 12
        || !bytes[..2].iter().all(u8::is_ascii_uppercase)
        || !bytes[2..11]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        || !bytes[11].is_ascii_digit()
    {
        return false;
    }
    // Letters count for two digits (A = 10), then every second digit from the right doubles.
    let digits: Vec<u32> = text
        .chars()
        .filter_map(|c| c.to_digit(36))
        .flat_map(|value| {
            [value / 10, value % 10]
                .into_iter()
                .skip(usize::from(value < 10))
        })
        .collect();
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(rank, digit)| match digit * (1 + rank as u32 % 2) {
            double if double > 9 => double - 9,
            single => single,
        })
        .sum();
    sum.is_multiple_of(10)
}

/// What the user typed, without spaces and in capitals, if it is an ISIN.
pub fn typed_isin(text: &str) -> Result<String, AppError> {
    let isin: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if is_isin(&isin) {
        Ok(isin)
    } else {
        Err(invalid(
            "Cet ISIN n'est pas valide. Il compte 12 caractères et commence par deux lettres, comme FR0000120271.",
        ))
    }
}

/// The titles of an export, once each, those still held first, then by name.
pub fn titles(statement: &Statement) -> Vec<Title> {
    let mut found: BTreeMap<&str, Title> = BTreeMap::new();
    let traded = statement
        .operations
        .operations
        .iter()
        .filter_map(|operation| operation.instrument.as_ref());
    let held = statement.positions.iter().map(|p| &p.instrument);
    for (instrument, held) in traded.map(|i| (i, false)).chain(held.map(|i| (i, true))) {
        let title = found.entry(&instrument.code).or_insert_with(|| Title {
            code: instrument.code.clone(),
            name: instrument.name.clone(),
            nature: instrument.nature,
            held: false,
        });
        title.held |= held;
    }
    let mut titles: Vec<Title> = found.into_values().collect();
    titles.sort_by_cached_key(|title| (!title.held, title.name.to_lowercase()));
    titles
}

/// The symbol without what each source writes its own way (`BRK.B`, `BRK/B`, `BRK-B`).
fn plain(symbol: &str) -> String {
    symbol
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase()
}

/// `XDWD.DE` is `XDWD` on the exchanges of `.DE`; no exchange for a suffix not known.
fn split(code: &str) -> (&str, &'static [&'static str]) {
    let (symbol, suffix) = code.rsplit_once('.').unwrap_or((code, ""));
    let exchanges = EXCHANGES
        .iter()
        .find(|(known, _)| *known == suffix)
        .map_or(&[][..], |(_, exchanges)| *exchanges);
    (symbol, exchanges)
}

/// Compares the symbol of XTB with what OpenFIGI answers for an ISIN.
pub fn judge(code: &str, listings: &[Listing]) -> Verdict {
    let (symbol, exchanges) = split(code);
    let here = |listing: &&Listing| {
        let exchange = listing.exch_code.as_deref();
        exchange.is_some_and(|exchange| exchanges.contains(&exchange))
    };
    let Some(name) = listings.iter().find_map(|listing| listing.name.clone()) else {
        return Verdict::Unknown;
    };
    let symbols: BTreeSet<String> = listings
        .iter()
        .filter(here)
        .filter_map(|listing| listing.ticker.clone())
        .collect();
    if symbols.iter().any(|found| plain(found) == plain(symbol)) {
        Verdict::Matches { name }
    } else {
        Verdict::Differs {
            name,
            symbols: symbols.into_iter().collect(),
        }
    }
}

/// The instruments of Vigie already checked under the symbol of XTB: the sources of their charts
/// come from OpenFIGI.
fn known_under(conn: &Connection, code: &str) -> Result<Vec<Candidate>, AppError> {
    let (symbol, exchanges) = split(code);
    let mut found: Vec<Candidate> = Vec::new();
    for (isin, name, exchange, listed) in repo::listed_instruments(conn)? {
        // `XDWD.DE` at Yahoo; an American symbol has no suffix.
        let listed = match exchange.as_str() {
            "US" => listed.as_str(),
            _ => listed.rsplit_once('.').map_or(listed.as_str(), |(s, _)| s),
        };
        if exchanges.contains(&exchange.as_str())
            && plain(listed) == plain(symbol)
            && !found.iter().any(|candidate| candidate.isin == isin)
        {
            found.push(Candidate { isin, name });
        }
    }
    Ok(found)
}

/// Where the names and the listings come from: the sessions of Vigie, or the answers of a test.
pub trait Sources: Sync {
    /// The instruments a text finds for a symbol of XTB, best first; an error when no source
    /// answered.
    fn search(
        &self,
        code: &str,
        text: &str,
    ) -> impl std::future::Future<Output = Result<Vec<Candidate>, AppError>> + Send;
    /// The listings of at most `BATCH_SIZE` ISINs, in order.
    fn listings(
        &self,
        isins: &[String],
    ) -> impl std::future::Future<Output = Result<Vec<Mapping>, AppError>> + Send;
}

/// What was found, in the order of the titles.
#[derive(Debug, Clone, PartialEq)]
pub struct Matches {
    pub found: Vec<Match>,
    /// The search or the check did not answer for some titles: more may be found later.
    pub partial: bool,
}

/// Looks for the ISIN of each title: an earlier confirmation, the instruments of Vigie, then the
/// search, by symbol and by name for what is left. Writes nothing.
pub async fn propose(
    db: &Db,
    sources: &impl Sources,
    titles: &[Title],
) -> Result<Matches, AppError> {
    let codes: Vec<String> = titles.iter().map(|title| title.code.clone()).collect();
    let mut found: Vec<Option<Match>> = db
        .call(move |conn| codes.iter().map(|code| from_vigie(conn, code)).collect())
        .await?;
    let mut partial = false;
    let mut seen: HashMap<String, Vec<Listing>> = HashMap::new();
    let mut suggested: Vec<Vec<Candidate>> = vec![Vec::new(); titles.len()];

    for by_symbol in [true, false] {
        let left: Vec<(usize, String)> = (0..titles.len())
            .filter(|&index| found[index].is_none())
            .map(|index| {
                let title = &titles[index];
                let text = if by_symbol {
                    split(&title.code).0
                } else {
                    &title.name
                };
                (index, text.to_owned())
            })
            .filter(|(_, text)| !text.is_empty())
            .flat_map(|(index, text)| {
                // XTB writes `SE1` for a symbol it had to rename: the plain one is asked too.
                let bare = text.trim_end_matches(|c: char| c.is_ascii_digit());
                let bare = (by_symbol && !bare.is_empty() && bare != text).then(|| bare.to_owned());
                // The plain one first: what it finds is the likelier.
                [bare, Some(text)]
                    .into_iter()
                    .flatten()
                    .map(move |text| (index, text))
            })
            .collect();
        let kept = if by_symbol { BY_SYMBOL } else { BY_NAME };
        let answers: Vec<_> = stream::iter(left)
            .map(|(index, text)| async move {
                (index, sources.search(&titles[index].code, &text).await)
            })
            .buffered(SEARCHES_AT_ONCE)
            .collect()
            .await;
        for (index, answer) in answers {
            let Ok(candidates) = answer else {
                partial = true;
                continue;
            };
            let mine = &mut suggested[index];
            for candidate in candidates.into_iter().take(kept) {
                if is_isin(&candidate.isin) && !mine.iter().any(|c| c.isin == candidate.isin) {
                    mine.push(candidate);
                }
            }
        }
        let asked: BTreeSet<String> = (0..titles.len())
            .filter(|&index| found[index].is_none())
            .flat_map(|index| suggested[index].iter().map(|c| c.isin.clone()))
            .filter(|isin| !seen.contains_key(isin))
            .collect();
        let asked: Vec<String> = asked.into_iter().collect();
        for batch in asked.chunks(BATCH_SIZE) {
            let Ok(answer) = sources.listings(batch).await else {
                // Without a check nothing is proposed: what is found stays a suggestion.
                partial = true;
                break;
            };
            for (isin, mapping) in batch.iter().zip(answer) {
                partial |= mapping.error.is_some();
                seen.insert(isin.clone(), mapping.data);
            }
        }
        for (index, title) in titles.iter().enumerate() {
            if found[index].is_some() {
                continue;
            }
            let matching: Vec<Candidate> = suggested[index]
                .iter()
                .filter(|candidate| {
                    seen.get(&candidate.isin).is_some_and(|listings| {
                        matches!(judge(&title.code, listings), Verdict::Matches { .. })
                    })
                })
                .cloned()
                .collect();
            if !matching.is_empty() {
                found[index] = Some(among(matching));
            }
        }
    }
    let found = found
        .into_iter()
        .zip(suggested)
        .map(|(found, candidates)| found.unwrap_or(Match::ToChoose { candidates }))
        .collect();
    Ok(Matches { found, partial })
}

/// One checked candidate is proposed; several are left to the user.
fn among(mut candidates: Vec<Candidate>) -> Match {
    if candidates.len() == 1 {
        Match::Proposed {
            candidate: candidates.remove(0),
        }
    } else {
        Match::ToChoose { candidates }
    }
}

/// What Vigie knows by itself, without asking anyone.
pub fn from_vigie(conn: &Connection, code: &str) -> Result<Option<Match>, AppError> {
    if let Some(isin) = repo::isin_by_alias(conn, catalogue::XTB, code)? {
        let name = repo::instrument_get(conn, &isin)?.map_or_else(|| isin.clone(), |i| i.name);
        return Ok(Some(Match::Known {
            candidate: Candidate { isin, name },
        }));
    }
    let known = known_under(conn, code)?;
    Ok((!known.is_empty()).then(|| among(known)))
}

/// Checks the ISIN the user typed or picked for a title.
pub async fn check(
    sources: &impl Sources,
    code: &str,
    isin: &str,
) -> Result<(String, Verdict), AppError> {
    let isin = typed_isin(isin)?;
    let mapping = sources
        .listings(std::slice::from_ref(&isin))
        .await?
        .into_iter()
        .next();
    match mapping {
        Some(mapping) if mapping.error.is_none() => {
            let verdict = judge(code, &mapping.data);
            Ok((isin, verdict))
        }
        _ => Err(invalid(
            "Cet ISIN n'a pas pu être vérifié pour l'instant. Réessaie dans une minute.",
        )),
    }
}

/// Writes the choices: the ISIN of each symbol, and a minimal sheet for an instrument Vigie does
/// not know. A sheet already there, even minimal, is left as it is. For the transaction of the
/// import: either all of it is written, or nothing.
pub fn associate(conn: &Connection, titles: &[Title], choices: &[Choice]) -> Result<(), AppError> {
    for choice in choices {
        if !is_isin(&choice.isin) {
            return Err(invalid(format!("ISIN invalide pour {}.", choice.code)));
        }
        let Some(title) = titles.iter().find(|title| title.code == choice.code) else {
            return Err(invalid(format!(
                "{} n'est pas dans ce fichier.",
                choice.code
            )));
        };
        if repo::instrument_get(conn, &choice.isin)?.is_none() {
            let name = [choice.name.as_deref(), Some(title.name.as_str())]
                .into_iter()
                .flatten()
                .map(str::trim)
                .find(|name| !name.is_empty())
                .unwrap_or(&choice.isin);
            repo::instrument_seed(conn, &choice.isin, name, title.nature.as_str())?;
        }
        repo::alias_save(conn, catalogue::XTB, &choice.code, &choice.isin)?;
    }
    Ok(())
}

/// Gives their ISIN to the operations and the positions. Refused while a title is left without
/// one: a purchase that is not on an instrument would be missing from the portfolio.
pub fn with_isins(conn: &Connection, statement: &mut Statement) -> Result<(), AppError> {
    let mut missing = BTreeSet::new();
    let mut fill = |instrument: &mut InstrumentRef, needed: bool| -> Result<(), AppError> {
        instrument.isin = repo::isin_by_alias(conn, catalogue::XTB, &instrument.code)?;
        if instrument.isin.is_none() && needed {
            missing.insert(instrument.code.clone());
        }
        Ok(())
    };
    for operation in &mut statement.operations.operations {
        let needed = matches!(operation.kind, Kind::Buy | Kind::Sell | Kind::Dividend);
        if let Some(instrument) = &mut operation.instrument {
            fill(instrument, needed)?;
        }
    }
    for position in &mut statement.positions {
        fill(&mut position.instrument, true)?;
    }
    if missing.is_empty() {
        return Ok(());
    }
    let missing: Vec<String> = missing.into_iter().collect();
    Err(invalid(format!(
        "Titres sans ISIN : {}.",
        missing.join(", ")
    )))
}

#[cfg(test)]
mod tests;
