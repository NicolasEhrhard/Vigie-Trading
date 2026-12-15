//! Funds that follow the same index (PLAN-6 § 4 and § 5.1): facts read from public pages, with
//! their date. Sorted by name, never by fees: Vigie points to no fund.

use std::sync::OnceLock;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

const CATALOGUE: &str = include_str!("../../data/etf-equivalents.json");
/// A line checked longer ago than this is shown « à vérifier ».
pub const STALE_DAYS: i64 = 365;

#[derive(Debug, Deserialize)]
struct Catalogue {
    indices: Vec<Index>,
    funds: Vec<Fund>,
}

#[derive(Debug, Deserialize)]
pub struct Index {
    pub key: String,
    pub label: String,
    words: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fund {
    pub isin: String,
    pub name: String,
    pub index: String,
    /// Yearly fees, in percent.
    pub ter: f64,
    pub replication: String,
    pub distribution: String,
    pub currency: String,
    pub pea: bool,
    pub domicile: String,
    pub checked: NaiveDate,
    pub url: String,
}

fn catalogue() -> &'static Catalogue {
    static PARSED: OnceLock<Catalogue> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(CATALOGUE).expect("catalogue d'ETF illisible"))
}

/// The words of the name of an index, without those that tell only how it is computed.
pub fn index_words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| {
            !matches!(
                word.as_str(),
                "" | "index" | "net" | "total" | "return" | "nr" | "tr" | "gr" | "eur" | "usd"
            )
        })
        .collect()
}

/// The index of a fund: from the catalogue when it lists the fund, else from the name of the
/// index Trade Republic gives.
pub fn index_of(isin: &str, underlying: Option<&str>) -> Option<&'static Index> {
    let catalogue = catalogue();
    let key = match catalogue.funds.iter().find(|fund| fund.isin == isin) {
        Some(fund) => fund.index.clone(),
        None => {
            let words = index_words(underlying?);
            return catalogue
                .indices
                .iter()
                .find(|index| index.words.contains(&words));
        }
    };
    catalogue.indices.iter().find(|index| index.key == key)
}

/// The funds of the catalogue that follow `index`, sorted by name.
pub fn funds_of(index: &Index) -> Vec<Fund> {
    let mut found: Vec<Fund> = catalogue()
        .funds
        .iter()
        .filter(|fund| fund.index == index.key)
        .cloned()
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

pub fn is_stale(checked: NaiveDate, today: NaiveDate) -> bool {
    (today - checked).num_days() > STALE_DAYS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_reads_and_every_fund_has_a_known_index() {
        let catalogue = catalogue();
        assert!(catalogue.funds.len() >= 10);
        for fund in &catalogue.funds {
            assert!(
                catalogue
                    .indices
                    .iter()
                    .any(|index| index.key == fund.index),
                "{}",
                fund.isin
            );
            assert!(fund.ter >= 0.0 && fund.ter < 2.0);
            assert_eq!(fund.isin.len(), 12);
        }
    }

    #[test]
    fn finds_the_index_by_the_fund_or_by_its_name() {
        let held = index_of("IE00B4L5Y983", None).unwrap();
        assert_eq!(held.key, "MSCI_WORLD");
        let named = index_of(
            "XX0000000000",
            Some("MSCI World Net Total Return USD Index"),
        )
        .unwrap();
        assert_eq!(named.key, "MSCI_WORLD");
        assert_eq!(
            index_of("XX0000000000", Some("S&P 500")).unwrap().key,
            "SP500"
        );
        assert!(index_of("XX0000000000", Some("MSCI World Small Cap")).is_none());
        assert!(index_of("XX0000000000", None).is_none());
    }

    #[test]
    fn sorted_by_name_not_by_fees() {
        let index = index_of("IE00B4L5Y983", None).unwrap();
        let funds = funds_of(index);
        let names: Vec<&str> = funds.iter().map(|fund| fund.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        assert!(funds.len() >= 4);
    }

    #[test]
    fn a_line_older_than_a_year_is_stale() {
        let checked: NaiveDate = "2025-09-01".parse().unwrap();
        assert!(is_stale(checked, "2026-12-15".parse().unwrap()));
        assert!(!is_stale(checked, "2026-06-01".parse().unwrap()));
    }
}
