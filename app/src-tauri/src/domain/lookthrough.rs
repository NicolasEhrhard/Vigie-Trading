//! What the funds hold (PLAN-4 § 5.6): the sectors of the portfolio once the funds are opened,
//! and what is really held of each company, from the first ten lines of each fund.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::domain::bilan::{self, Group};

const NO_DETAIL: &str = "ETF (sans détail)";
const OTHER_ASSETS: &str = "Autres actifs";
const CRYPTO: &str = "Crypto-monnaies";
const UNCLASSIFIED: &str = "Non classé";
/// Companies listed.
const SHOWN: usize = 15;

/// The sectors of Yahoo, in French.
const SECTORS: [(&str, &str); 11] = [
    ("technology", "Technologie"),
    ("financial_services", "Finance"),
    ("healthcare", "Santé"),
    ("consumer_cyclical", "Consommation cyclique"),
    ("consumer_defensive", "Consommation de base"),
    ("industrials", "Industrie"),
    ("communication_services", "Communication"),
    ("energy", "Énergie"),
    ("basic_materials", "Matériaux"),
    ("utilities", "Services aux collectivités"),
    ("realestate", "Immobilier"),
];

/// The common sector of a sector of Trade Republic.
fn tr_sector(id: &str) -> &'static str {
    let key = match id {
        "software" | "computers" | "electronics" => "technology",
        "banking" | "insurance" | "holdings" => "financial_services",
        "pharma" | "health" | "biotech" => "healthcare",
        "consumer" | "trade" | "shopping" | "tourism" | "textiles" | "automobiles" => {
            "consumer_cyclical"
        }
        "food" | "alcoholtobacco" => "consumer_defensive",
        "aviation" | "constructions" | "machinery" | "transportation" | "electrics" | "print"
        | "services" | "environment" => "industrials",
        "communication" => "communication_services",
        "oil" => "energy",
        "chemicals" | "mining" | "materials" | "forestry" => "basic_materials",
        // For Trade Republic, « energy » is the suppliers of power.
        "energy" => "utilities",
        "realestate" => "realestate",
        _ => return UNCLASSIFIED,
    };
    sector_label(key).unwrap_or(UNCLASSIFIED)
}

fn sector_label(key: &str) -> Option<&'static str> {
    SECTORS
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, label)| *label)
}

/// One of the first lines of a fund.
#[derive(Debug, Clone, PartialEq)]
pub struct FundLine {
    pub symbol: String,
    pub name: String,
    /// Share of the fund, from 0 to 1.
    pub weight: f64,
}

/// What Yahoo tells of a fund.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FundContent {
    pub lines: Vec<FundLine>,
    /// `(common sector, weight)`, as given.
    pub sectors: Vec<(&'static str, f64)>,
    /// Part of the fund held in shares, from 0 to 1.
    pub stock_share: Option<f64>,
}

/// Reads the `topHoldings` of a `quoteSummary`; `None` when it says nothing of the fund.
pub fn fund_content(json: &str) -> Option<FundContent> {
    let answer: Value = serde_json::from_str(json).ok()?;
    let top = answer.pointer("/quoteSummary/result/0/topHoldings")?;
    let list = |name: &str| top.get(name).and_then(Value::as_array);
    // A missing value is an empty object.
    let raw = |value: Option<&Value>| value?.get("raw")?.as_f64();
    let text = |value: &Value, name: &str| value.get(name)?.as_str().map(str::to_owned);

    let lines: Vec<FundLine> = list("holdings")
        .into_iter()
        .flatten()
        .filter_map(|line| {
            Some(FundLine {
                symbol: text(line, "symbol").unwrap_or_default(),
                name: text(line, "holdingName")?,
                weight: raw(line.get("holdingPercent")).filter(|weight| *weight > 0.0)?,
            })
        })
        .collect();
    let sectors: Vec<(&'static str, f64)> = list("sectorWeightings")
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .flatten()
        .filter_map(|(key, weight)| {
            Some((
                sector_label(key)?,
                raw(Some(weight)).filter(|weight| *weight > 0.0)?,
            ))
        })
        .collect();
    let stock_share = raw(top.get("stockPosition")).map(|share| share.clamp(0.0, 1.0));
    // A fund without shares has no sector, and that is a detail too.
    if lines.is_empty() && sectors.is_empty() && stock_share != Some(0.0) {
        return None;
    }
    Some(FundContent {
        lines,
        sectors,
        stock_share,
    })
}

/// One instrument held, whatever the number of accounts.
#[derive(Debug, Clone)]
pub struct Held {
    pub isin: String,
    pub name: String,
    /// `STOCK`, `ETF`, `CRYPTO` or another kind.
    pub kind: String,
    pub value: f64,
    /// Identifier of the sector of Trade Republic.
    pub sector_id: Option<String>,
    /// Yahoo symbols of the instrument.
    pub symbols: Vec<String>,
    pub fund: Option<FundContent>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exposure {
    pub name: String,
    pub direct: f64,
    pub via_funds: f64,
    pub total: f64,
    /// Weight in the portfolio, in %.
    pub pct: f64,
    /// Lines of the portfolio holding the company, when there are at least two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct Inside {
    /// The real sectors.
    pub sectors: Vec<Group>,
    /// The fifteen companies held the most.
    pub companies: Vec<Exposure>,
}

fn real_sectors(held: &[Held]) -> Vec<Group> {
    let mut parts: Vec<(String, f64)> = Vec::new();
    for line in held {
        let mut add = |label: &str, value: f64| {
            if value > 0.0 {
                parts.push((label.to_owned(), value));
            }
        };
        match line.kind.as_str() {
            "CRYPTO" => add(CRYPTO, line.value),
            "ETF" => {
                let Some(fund) = &line.fund else {
                    add(NO_DETAIL, line.value);
                    continue;
                };
                let in_shares = line.value * fund.stock_share.unwrap_or(1.0);
                // What is not in shares: cash, bonds.
                let rest = line.value - in_shares;
                if rest > line.value * 1e-9 {
                    add(OTHER_ASSETS, rest);
                }
                let sum: f64 = fund.sectors.iter().map(|(_, weight)| weight).sum();
                if sum > 0.0 {
                    for (label, weight) in &fund.sectors {
                        add(label, in_shares * weight / sum);
                    }
                } else {
                    add(NO_DETAIL, in_shares);
                }
            }
            _ => add(
                line.sector_id.as_deref().map_or(UNCLASSIFIED, tr_sector),
                line.value,
            ),
        }
    }
    bilan::group(parts)
}

/// A name without what tells the legal form or the class of the shares.
fn normalise(name: &str) -> String {
    let plain: String = name
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            // « S.A. » is « sa ».
            '.' => None,
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => Some('a'),
            'ç' => Some('c'),
            'è' | 'é' | 'ê' | 'ë' => Some('e'),
            'ì' | 'í' | 'î' | 'ï' => Some('i'),
            'ñ' => Some('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => Some('o'),
            'ù' | 'ú' | 'û' | 'ü' => Some('u'),
            c if c.is_alphanumeric() => Some(c),
            _ => Some(' '),
        })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut kept = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let word = words[index];
        if word == "class" && matches!(words.get(index + 1), Some(&("a" | "b" | "c"))) {
            index += 2;
            continue;
        }
        if !matches!(word, "inc" | "corp" | "sa" | "se" | "plc" | "ag" | "nv") {
            kept.push(word);
        }
        index += 1;
    }
    kept.join(" ")
}

/// The name of a company known by the lines of funds only: the class is not part of it.
fn without_class(name: &str) -> &str {
    [" Class A", " Class B", " Class C"]
        .iter()
        .find_map(|class| name.strip_suffix(class))
        .unwrap_or(name)
}

#[derive(Default)]
struct Company {
    name: String,
    symbols: BTreeSet<String>,
    names: BTreeSet<String>,
    direct: f64,
    via_funds: f64,
    /// ISIN of each line holding it.
    sources: BTreeSet<String>,
}

/// The company with this symbol, else with this name; a new one when neither is known.
fn find(companies: &mut Vec<Company>, symbol: &str, name: &str) -> usize {
    let normal = normalise(name);
    let by_symbol = || {
        companies
            .iter()
            .position(|company| !symbol.is_empty() && company.symbols.contains(symbol))
    };
    let by_name = || {
        companies
            .iter()
            .position(|company| !normal.is_empty() && company.names.contains(&normal))
    };
    let index = by_symbol().or_else(by_name).unwrap_or_else(|| {
        companies.push(Company::default());
        companies.len() - 1
    });
    if !normal.is_empty() {
        companies[index].names.insert(normal);
    }
    if !symbol.is_empty() {
        companies[index].symbols.insert(symbol.to_owned());
    }
    index
}

fn exposures(held: &[Held]) -> Vec<Exposure> {
    let total: f64 = held.iter().map(|line| line.value).sum();
    let mut companies: Vec<Company> = Vec::new();
    // The shares held directly first: they give their name to the company.
    for line in held.iter().filter(|line| line.kind == "STOCK") {
        let index = find(&mut companies, "", &line.name);
        let company = &mut companies[index];
        company.symbols.extend(line.symbols.iter().cloned());
        if company.name.is_empty() {
            company.name = line.name.clone();
        }
        company.direct += line.value;
        company.sources.insert(line.isin.clone());
    }
    // Funds in a fixed order, so that a company of funds only keeps the same name.
    let funds: BTreeMap<&str, &Held> = held
        .iter()
        .filter(|line| line.kind == "ETF")
        .map(|line| (line.isin.as_str(), line))
        .collect();
    for (isin, line) in funds {
        for part in line.fund.iter().flat_map(|fund| &fund.lines) {
            let index = find(&mut companies, &part.symbol, &part.name);
            let company = &mut companies[index];
            if company.name.is_empty() {
                company.name = without_class(&part.name).to_owned();
            }
            company.via_funds += line.value * part.weight;
            company.sources.insert(isin.to_owned());
        }
    }
    let mut found: Vec<Exposure> = companies
        .into_iter()
        .map(|company| {
            let held = company.direct + company.via_funds;
            Exposure {
                name: company.name,
                direct: company.direct,
                via_funds: company.via_funds,
                total: held,
                pct: if total > 0.0 {
                    held / total * 100.0
                } else {
                    0.0
                },
                lines: (company.sources.len() >= 2).then_some(company.sources.len()),
            }
        })
        .filter(|exposure| exposure.total > 0.0)
        .collect();
    found.sort_by(|a, b| b.total.total_cmp(&a.total).then(a.name.cmp(&b.name)));
    found.truncate(SHOWN);
    found
}

/// The inside view of what is held; `None` when no fund is, as it would change nothing.
pub fn inside(held: &[Held]) -> Option<Inside> {
    held.iter().any(|line| line.kind == "ETF").then(|| Inside {
        sectors: real_sectors(held),
        companies: exposures(held),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(isin: &str, name: &str, kind: &str, value: f64) -> Held {
        Held {
            isin: isin.into(),
            name: name.into(),
            kind: kind.into(),
            value,
            sector_id: None,
            symbols: Vec::new(),
            fund: None,
        }
    }

    fn part(symbol: &str, name: &str, weight: f64) -> FundLine {
        FundLine {
            symbol: symbol.into(),
            name: name.into(),
            weight,
        }
    }

    fn fund(isin: &str, value: f64, content: FundContent) -> Held {
        Held {
            fund: Some(content),
            ..held(isin, isin, "ETF", value)
        }
    }

    fn value_of(groups: &[Group], label: &str) -> f64 {
        groups
            .iter()
            .find(|group| group.label == label)
            .map_or(0.0, |group| group.value)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn normalises_the_weights_of_the_sectors_of_a_fund() {
        // Weights summing to 50 %: they are brought back to the whole fund.
        let content = FundContent {
            sectors: vec![("Technologie", 0.3), ("Santé", 0.2)],
            ..FundContent::default()
        };
        let sectors = real_sectors(&[fund("F1", 1000.0, content)]);
        assert!(near(value_of(&sectors, "Technologie"), 600.0));
        assert!(near(value_of(&sectors, "Santé"), 400.0));
        assert!(near(sectors.iter().map(|g| g.pct).sum(), 100.0));
    }

    #[test]
    fn puts_what_is_not_in_shares_in_other_assets() {
        let content = FundContent {
            sectors: vec![("Technologie", 1.0)],
            stock_share: Some(0.9),
            ..FundContent::default()
        };
        // A fund of bonds: no share and no sector.
        let bonds = FundContent {
            stock_share: Some(0.0),
            ..FundContent::default()
        };
        let sectors = real_sectors(&[fund("F1", 1000.0, content), fund("F2", 200.0, bonds)]);
        assert!(near(value_of(&sectors, "Technologie"), 900.0));
        assert!(near(value_of(&sectors, OTHER_ASSETS), 300.0));
        assert!(near(value_of(&sectors, NO_DETAIL), 0.0));
    }

    #[test]
    fn keeps_a_fund_without_data_and_the_crypto_currencies_apart() {
        let sectors = real_sectors(&[
            held("F1", "Fonds", "ETF", 500.0),
            held("C1", "Bitcoin", "CRYPTO", 100.0),
        ]);
        assert!(near(value_of(&sectors, NO_DETAIL), 500.0));
        assert!(near(value_of(&sectors, CRYPTO), 100.0));
        assert_eq!(fund_content("{}"), None);
        assert_eq!(
            fund_content(r#"{"quoteSummary":{"result":[{"topHoldings":{"holdings":[]}}]}}"#),
            None
        );
    }

    #[test]
    fn reads_the_funds_of_the_samples() {
        let world = fund_content(include_str!(
            "../../../docs/yahoo-samples/quoteSummary-EUNL.DE.json"
        ))
        .unwrap();
        assert_eq!(world.lines.len(), 10);
        assert_eq!(world.lines[0].symbol, "AAPL");
        assert_eq!(world.sectors.len(), 11);
        assert!(near(world.stock_share.unwrap(), 0.995));
        // A synthetic fund: sectors without lines.
        let synthetic = fund_content(include_str!(
            "../../../docs/yahoo-samples/quoteSummary-CW8.PA.json"
        ))
        .unwrap();
        assert!(synthetic.lines.is_empty());
        assert_eq!(synthetic.sectors.len(), 11);
    }

    #[test]
    fn matches_a_line_by_symbol_then_by_name() {
        let mut by_symbol = held("S1", "Alphabet (A)", "STOCK", 100.0);
        by_symbol.symbols = vec!["GOOGL".into(), "ABEA.DE".into()];
        let by_name = held("S2", "L'Oréal S.A.", "STOCK", 200.0);
        let content = FundContent {
            lines: vec![
                part("GOOGL", "Alphabet Inc Class A", 0.02),
                // The other class: found by its name.
                part("GOOG", "Alphabet Inc Class C", 0.01),
                part("OR.PA", "L'Oreal SA", 0.05),
            ],
            ..FundContent::default()
        };
        let found = exposures(&[by_symbol, by_name, fund("F1", 1000.0, content)]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].name, "L'Oréal S.A.");
        assert!(near(found[0].direct, 200.0) && near(found[0].via_funds, 50.0));
        // The class C joins the company through the name of the line of the class A.
        assert_eq!(found[1].name, "Alphabet (A)");
        assert!(near(found[1].via_funds, 30.0), "{found:?}");
        assert_eq!(normalise("Alphabet Inc. Class C"), "alphabet");
        assert_eq!(normalise("ASML Holding N.V."), "asml holding");
    }

    #[test]
    fn counts_the_lines_that_hold_a_company() {
        let content = |weight| FundContent {
            lines: vec![
                part("AAPL", "Apple Inc", weight),
                part("GOOG", "Alphabet Inc Class C", 0.01),
            ],
            ..FundContent::default()
        };
        let mut apple = held("S1", "Apple", "STOCK", 100.0);
        apple.symbols = vec!["AAPL".into()];
        let portfolio = [
            apple,
            held("S2", "Seule", "STOCK", 700.0),
            fund("F1", 1000.0, content(0.05)),
            fund("F2", 2000.0, content(0.07)),
        ];
        let found = exposures(&portfolio);
        assert_eq!(found[0].name, "Seule");
        assert_eq!(found[0].lines, None);
        assert_eq!(found[1].name, "Apple");
        assert_eq!(found[1].lines, Some(3));
        assert!(near(found[1].total, 290.0), "{found:?}");
        assert!(near(found[1].pct, 290.0 / 3800.0 * 100.0));
        // A company of funds only, held by two of them.
        assert_eq!(found[2].name, "Alphabet Inc");
        assert_eq!(found[2].lines, Some(2));
    }

    #[test]
    fn lists_fifteen_companies_at_most_and_only_with_a_fund() {
        let shares: Vec<Held> = (0..20)
            .map(|n| held(&format!("S{n}"), &format!("Société {n}"), "STOCK", 10.0))
            .collect();
        assert!(inside(&shares).is_none());
        let mut with_fund = shares;
        with_fund.push(held("F1", "Fonds", "ETF", 10.0));
        assert_eq!(inside(&with_fund).unwrap().companies.len(), 15);
    }

    #[test]
    fn brings_the_sectors_of_trade_republic_to_the_common_ones() {
        let table = [
            ("Technologie", "software computers electronics"),
            ("Finance", "banking insurance holdings"),
            ("Santé", "pharma health biotech"),
            (
                "Consommation cyclique",
                "consumer trade shopping tourism textiles automobiles",
            ),
            ("Consommation de base", "food alcoholtobacco"),
            (
                "Industrie",
                "aviation constructions machinery transportation electrics print services environment",
            ),
            ("Communication", "communication"),
            ("Énergie", "oil"),
            ("Matériaux", "chemicals mining materials forestry"),
            ("Services aux collectivités", "energy"),
            ("Immobilier", "realestate"),
            (UNCLASSIFIED, "largecap multiple nimporte"),
        ];
        for (label, ids) in table {
            for id in ids.split(' ') {
                assert_eq!(tr_sector(id), label, "{id}");
            }
        }
        let mut share = held("S1", "Action", "STOCK", 100.0);
        share.sector_id = Some("oil".into());
        let sectors = real_sectors(&[share, held("S2", "Sans secteur", "STOCK", 50.0)]);
        assert!(near(value_of(&sectors, "Énergie"), 100.0));
        assert!(near(value_of(&sectors, UNCLASSIFIED), 50.0));
    }
}
