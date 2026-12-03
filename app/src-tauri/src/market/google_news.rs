//! Press headlines from the RSS feed of the Google News search, in French.
//!
//! Only the words searched leave the computer: the name of an instrument or the subject of a
//! theme. Never a quantity, an amount or an account.

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::market::{Market, GOOGLE_NEWS};

const URL: &str = "https://news.google.com/rss/search";
const TOPIC: &str = "rss";
const AGENT: &str = "Vigie";

/// Pages of prices and of leveraged products, which are not news.
const NOISE: [&str; 9] = [
    "cours action",
    "cotation bourse",
    "cours warrant",
    "warrant",
    "turbo",
    "cours et graphiques",
    "graphiques ",
    "- certificat",
    "leverage x",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Headline {
    /// Unix seconds UTC.
    pub ts: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub url: String,
}

impl Market {
    /// The headlines found for a search, as the feed gives them.
    pub async fn headlines(&self, query: &str) -> Result<Vec<Headline>, AppError> {
        // Google gives far more results when the spaces are written « + ».
        let words = urlencoding::encode(query).replace("%20", "+");
        let url = format!("{URL}?q={words}&hl=fr&gl=FR&ceid=FR:fr");
        let request = self.http.get(url).header("User-Agent", AGENT);
        let response = self.fetch(GOOGLE_NEWS, TOPIC, request).await?;
        if response.status >= 400 {
            // The body is a whole web page: the status is enough.
            let message = format!("HTTP {}", response.status);
            return Err(self.unusable(GOOGLE_NEWS, TOPIC, message).await);
        }
        match parse(&response.body) {
            Ok(found) => Ok(found),
            Err(message) => Err(self.unusable(GOOGLE_NEWS, TOPIC, message).await),
        }
    }
}

#[derive(Default)]
struct Item {
    title: String,
    link: String,
    date: String,
    source: String,
}

/// The items of an RSS 2.0 feed. An item without title, date or `https://` link is left out.
pub fn parse(body: &str) -> Result<Vec<Headline>, String> {
    let mut reader = Reader::from_str(body);
    let mut found = Vec::new();
    let mut item: Option<Item> = None;
    let mut field = String::new();
    let mut is_feed = false;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("unreadable feed: {error}"))?;
        let text = match event {
            Event::Start(start) => {
                match start.name().as_ref() {
                    "rss" => is_feed = true,
                    "item" => item = Some(Item::default()),
                    name => field = name.to_owned(),
                }
                continue;
            }
            Event::End(end) => {
                if end.name().as_ref() == "item" {
                    found.extend(item.take().and_then(headline));
                }
                field.clear();
                continue;
            }
            Event::Text(text) => text.xml10_content().into_owned(),
            Event::CData(data) => data.xml10_content().into_owned(),
            Event::GeneralRef(reference) => match reference.resolve_char_ref() {
                Ok(Some(character)) => character.to_string(),
                _ => match reference.xml10_content().as_ref() {
                    "amp" => "&".into(),
                    "lt" => "<".into(),
                    "gt" => ">".into(),
                    "quot" => "\"".into(),
                    "apos" => "'".into(),
                    _ => continue,
                },
            },
            Event::Eof => break,
            _ => continue,
        };
        let Some(item) = item.as_mut() else {
            continue;
        };
        match field.as_str() {
            "title" => item.title.push_str(&text),
            "link" => item.link.push_str(&text),
            "pubDate" => item.date.push_str(&text),
            "source" => item.source.push_str(&text),
            _ => {}
        }
    }
    if !is_feed {
        return Err("unreadable feed: not an RSS document".into());
    }
    Ok(found)
}

fn headline(item: Item) -> Option<Headline> {
    let ts = chrono::DateTime::parse_from_rfc2822(item.date.trim())
        .ok()?
        .timestamp();
    let source = Some(item.source.trim().to_owned()).filter(|source| !source.is_empty());
    // Google writes « Title - Source ».
    let mut title = item.title.trim();
    if let Some(source) = &source {
        title = title
            .strip_suffix(source.as_str())
            .and_then(|rest| rest.strip_suffix(" - "))
            .unwrap_or(title);
    }
    let url = item.link.trim();
    if title.is_empty() || !url.starts_with("https://") {
        return None;
    }
    Some(Headline {
        ts,
        title: title.to_owned(),
        source,
        url: url.to_owned(),
    })
}

/// Lower case without accents nor punctuation, words separated by one space.
fn plain(text: &str) -> String {
    let folded: String = text
        .to_lowercase()
        .chars()
        .map(|character| match character {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            other if other.is_alphanumeric() => other,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name as the press writes it: without the class of share nor the legal form.
pub fn press_name(name: &str) -> String {
    const FORMS: [&str; 14] = [
        "sa",
        "se",
        "ag",
        "nv",
        "plc",
        "inc",
        "corp",
        "corporation",
        "ltd",
        "spa",
        "adr",
        "co",
        "company",
        "holding",
    ];
    let before = name.split('(').next().unwrap_or(name);
    let mut words: Vec<&str> = before.split_whitespace().collect();
    while words.len() > 1 {
        let last = plain(words[words.len() - 1]).replace(' ', "");
        if !FORMS.contains(&last.as_str()) {
            break;
        }
        words.pop();
    }
    words.join(" ").trim_end_matches([',', '.']).to_owned()
}

/// Whether the title speaks of `name`, as whole words.
pub fn mentions(title: &str, name: &str) -> bool {
    let name = plain(name);
    !name.is_empty() && format!(" {} ", plain(title)).contains(&format!(" {name} "))
}

/// Keeps the news since `since`, most recent first: no page of prices, no title twice.
pub fn select(mut found: Vec<Headline>, since: i64, count: usize) -> Vec<Headline> {
    found.retain(|headline| {
        let lower = headline.title.to_lowercase();
        headline.ts >= since && !NOISE.iter().any(|noise| lower.contains(noise))
    });
    found.sort_by_key(|headline| std::cmp::Reverse(headline.ts));
    let mut seen = std::collections::HashSet::new();
    found.retain(|headline| seen.insert(plain(&headline.title)));
    found.truncate(count);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel>
      <title>Recherche</title><link>https://news.google.com/search</link>
      <item><title>L&#39;action Société &amp; Cie monte - Le Journal</title>
        <link>https://news.google.com/rss/articles/a?oc=5</link>
        <pubDate>Wed, 02 Dec 2026 08:00:00 GMT</pubDate>
        <description>&lt;a href="x"&gt;résumé&lt;/a&gt;</description>
        <source url="https://journal.example">Le Journal</source></item>
      <item><title><![CDATA[Sans lien sûr]]></title><link>http://example.com</link>
        <pubDate>Wed, 02 Dec 2026 09:00:00 GMT</pubDate></item>
      <item><title>Sans date</title><link>https://example.com/b</link></item>
    </channel></rss>"#;

    #[test]
    fn reads_the_items_of_a_feed() {
        let found = parse(FEED).unwrap();
        assert_eq!(
            found,
            [Headline {
                ts: 1_796_198_400,
                title: "L'action Société & Cie monte".into(),
                source: Some("Le Journal".into()),
                url: "https://news.google.com/rss/articles/a?oc=5".into(),
            }]
        );
    }

    #[test]
    fn refuses_what_is_not_a_feed() {
        assert!(parse("<html><body>Unusual traffic</body></html>").is_err());
        assert!(parse("<rss><channel></wrong></rss>").is_err());
    }

    #[test]
    fn writes_a_name_the_way_the_press_does() {
        assert_eq!(press_name("Alphabet (A)"), "Alphabet");
        assert_eq!(press_name("ASML Holding N.V."), "ASML");
        assert_eq!(press_name("Air Liquide S.A."), "Air Liquide");
        assert_eq!(press_name("TotalEnergies"), "TotalEnergies");
        assert_eq!(press_name("SA"), "SA");
    }

    #[test]
    fn finds_a_name_as_whole_words_without_accents() {
        assert!(mentions("L'Oréal : résultats en hausse", "L'Oreal"));
        assert!(mentions("Hausse chez AIR LIQUIDE.", "Air Liquide"));
        assert!(!mentions("La métallurgie recule", "Meta"));
        assert!(!mentions("Titre", ""));
    }

    #[test]
    fn keeps_recent_news_without_price_pages_nor_doubles() {
        let headline = |ts: i64, title: &str| Headline {
            ts,
            title: title.into(),
            source: None,
            url: "https://example.com".into(),
        };
        let kept = select(
            vec![
                headline(10, "Trop vieux"),
                headline(20, "Résultats annuels"),
                headline(30, "HERMES Cours Action RMS"),
                headline(40, "Résultats annuels !"),
                headline(50, "Nouveau directeur"),
            ],
            15,
            5,
        );
        let titles: Vec<&str> = kept.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["Nouveau directeur", "Résultats annuels !"]);
    }
}
