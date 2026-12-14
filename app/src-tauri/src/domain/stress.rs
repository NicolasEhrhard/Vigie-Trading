//! « Et si ? » (PLAN-5 § 5.5): the portfolio cut into disjoint parts, then shocked. Every
//! euro belongs to one part only, so no fall is ever counted twice.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Over 100 % by no more than this is the rounding of the file.
pub const ROUNDING: f64 = 0.001;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Class {
    Stock,
    Fund,
    Crypto,
    Other,
    Cash,
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stock => "Actions",
            Self::Fund => "Fonds",
            Self::Crypto => "Crypto-monnaies",
            Self::Other => "Autres",
            Self::Cash => "Liquidités",
        }
    }
}

/// What the weights of a composition stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Exposure {
    /// What the fund holds.
    Physical,
    /// The index it follows: an approximation.
    Index,
    /// The guarantee of a swap: it says nothing of the exposure.
    Collateral,
}

impl Exposure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Physical => "PHYSICAL",
            Self::Index => "INDEX",
            Self::Collateral => "COLLATERAL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Nature {
    Equity,
    Bond,
    Cash,
    Derivative,
    Fund,
    Other,
}

impl Nature {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Equity => "EQUITY",
            Self::Bond => "BOND",
            Self::Cash => "CASH",
            Self::Derivative => "DERIVATIVE",
            Self::Fund => "FUND",
            Self::Other => "OTHER",
        }
    }

    /// Whether it exposes to whoever issued it.
    fn has_issuer(self) -> bool {
        matches!(self, Self::Equity | Self::Bond)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub isin: Option<String>,
    /// Documented by the file or the user; groups classes of shares and subsidiaries.
    pub issuer: Option<String>,
    pub name: String,
    /// Share of the fund, from 0 to 1, as imported.
    pub weight: f64,
    pub nature: Nature,
    pub sector: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Composition {
    pub source: String,
    /// `None`: an indication only.
    pub as_of: Option<NaiveDate>,
    pub exposure: Exposure,
    pub parts: Vec<Part>,
}

impl Composition {
    pub fn coverage(&self) -> f64 {
        self.parts.iter().map(|part| part.weight).sum()
    }
}

/// One line held, once for its instrument.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub isin: String,
    pub name: String,
    pub class: Class,
    /// `None` when nothing prices it.
    pub value: Option<f64>,
    /// Sector of a company.
    pub sector: Option<String>,
    pub composition: Option<Composition>,
    /// Sectors of a fund as estimated elsewhere, used without a composition.
    pub fund_sectors: Vec<(String, f64)>,
    /// A swap fund: what it holds is not what it follows.
    pub synthetic: bool,
}

/// A part of the portfolio that no other holds.
#[derive(Debug, Clone, PartialEq)]
struct Slice {
    line: usize,
    value: f64,
    issuer: Option<String>,
    sector: Option<String>,
    /// Found inside a fund.
    inside: bool,
}

/// The issuer of each instrument a composition documents.
pub(crate) fn issuers(positions: &[Position]) -> HashMap<String, String> {
    positions
        .iter()
        .filter_map(|position| position.composition.as_ref())
        .filter(|composition| composition.exposure != Exposure::Collateral)
        .flat_map(|composition| &composition.parts)
        .filter_map(|part| Some((part.isin.clone()?, part.issuer.clone()?)))
        .collect()
}

fn issuer_key(known: &HashMap<String, String>, isin: &str) -> String {
    known.get(isin).cloned().unwrap_or_else(|| isin.to_owned())
}

fn slices(positions: &[Position]) -> Vec<Slice> {
    let known = issuers(positions);
    let mut found = Vec::new();
    for (line, position) in positions.iter().enumerate() {
        let Some(value) = position.value else {
            continue;
        };
        let whole = |sector: Option<String>, issuer: Option<String>| Slice {
            line,
            value,
            issuer,
            sector,
            inside: false,
        };
        let composition = position
            .composition
            .as_ref()
            .filter(|composition| composition.exposure != Exposure::Collateral);
        if let Some(composition) = composition {
            let coverage = composition.coverage();
            // Within the tolerance, the excess is taken back from every part alike.
            let scale = if coverage > 1.0 { 1.0 / coverage } else { 1.0 };
            for part in &composition.parts {
                let issuer = part
                    .issuer
                    .clone()
                    .or_else(|| part.isin.as_deref().map(|isin| issuer_key(&known, isin)))
                    .filter(|_| part.nature.has_issuer());
                found.push(Slice {
                    line,
                    value: value * part.weight * scale,
                    issuer,
                    sector: part.sector.clone(),
                    inside: true,
                });
            }
            let residual = value * (1.0 - coverage).max(0.0);
            if residual > value * 1e-9 {
                found.push(Slice {
                    value: residual,
                    ..whole(None, None)
                });
            }
            continue;
        }
        match position.class {
            Class::Stock => found.push(whole(
                position.sector.clone(),
                Some(issuer_key(&known, &position.isin)),
            )),
            Class::Fund => {
                // The sectors of a swap fund would be those of its guarantee.
                let sum: f64 = position.fund_sectors.iter().map(|(_, weight)| weight).sum();
                if sum > 0.0 && !position.synthetic && position.composition.is_none() {
                    for (sector, weight) in &position.fund_sectors {
                        found.push(Slice {
                            value: value * weight / sum.max(1.0),
                            inside: true,
                            ..whole(Some(sector.clone()), None)
                        });
                    }
                    let residual = value * (1.0 - sum).max(0.0);
                    if residual > value * 1e-9 {
                        found.push(Slice {
                            value: residual,
                            ..whole(None, None)
                        });
                    }
                } else {
                    found.push(whole(None, None));
                }
            }
            _ => found.push(whole(position.sector.clone(), None)),
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Via {
    pub isin: String,
    pub name: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issuer {
    pub key: String,
    pub name: String,
    pub direct: f64,
    pub via: Vec<Via>,
    pub total: f64,
}

/// What the portfolio is exposed to, company by company and sector by sector.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inside {
    pub capital: f64,
    pub issuers: Vec<Issuer>,
    pub sectors: Vec<(String, f64)>,
    /// Share of the value whose company, and sector, are known.
    pub issuer_coverage: f64,
    pub sector_coverage: f64,
}

pub fn exposure(positions: &[Position]) -> Inside {
    let slices = slices(positions);
    let known = issuers(positions);
    // The name of a company: the one of the line held directly, else the first of a file.
    let mut names: HashMap<String, &str> = HashMap::new();
    for position in positions {
        if position.class == Class::Stock {
            names.insert(issuer_key(&known, &position.isin), &position.name);
        }
    }
    for position in positions {
        for part in position.composition.iter().flat_map(|one| &one.parts) {
            let key = part
                .issuer
                .clone()
                .or_else(|| part.isin.as_deref().map(|isin| issuer_key(&known, isin)));
            if let Some(key) = key {
                names.entry(key).or_insert(&part.name);
            }
        }
    }
    let mut found: BTreeMap<&str, Issuer> = BTreeMap::new();
    let mut sectors: BTreeMap<&str, f64> = BTreeMap::new();
    let (mut capital, mut named, mut classed) = (0.0, 0.0, 0.0);
    for slice in &slices {
        let position = &positions[slice.line];
        capital += slice.value;
        if let Some(sector) = &slice.sector {
            classed += slice.value;
            *sectors.entry(sector).or_default() += slice.value;
        }
        let Some(key) = &slice.issuer else {
            continue;
        };
        named += slice.value;
        let issuer = found.entry(key).or_insert_with(|| Issuer {
            key: key.clone(),
            name: names
                .get(key.as_str())
                .map_or_else(|| key.clone(), |name| (*name).to_owned()),
            direct: 0.0,
            via: Vec::new(),
            total: 0.0,
        });
        issuer.total += slice.value;
        if slice.inside {
            match issuer.via.iter_mut().find(|via| via.isin == position.isin) {
                Some(via) => via.value += slice.value,
                None => issuer.via.push(Via {
                    isin: position.isin.clone(),
                    name: position.name.clone(),
                    value: slice.value,
                }),
            }
        } else {
            issuer.direct += slice.value;
        }
    }
    let mut issuers: Vec<Issuer> = found.into_values().collect();
    issuers.sort_by(|a, b| b.total.total_cmp(&a.total));
    let mut sectors: Vec<(String, f64)> = sectors
        .into_iter()
        .map(|(sector, value)| (sector.to_owned(), value))
        .collect();
    sectors.sort_by(|a, b| b.1.total_cmp(&a.1));
    let share = |value: f64| if capital > 0.0 { value / capital } else { 0.0 };
    Inside {
        capital,
        issuers,
        sectors,
        issuer_coverage: share(named),
        sector_coverage: share(classed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(isin: &str, class: Class, value: f64, sector: Option<&str>) -> Position {
        Position {
            isin: isin.into(),
            name: isin.into(),
            class,
            value: Some(value),
            sector: sector.map(str::to_owned),
            composition: None,
            fund_sectors: Vec::new(),
            synthetic: false,
        }
    }

    fn part(isin: &str, weight: f64, sector: Option<&str>) -> Part {
        Part {
            isin: Some(isin.into()),
            issuer: None,
            name: isin.into(),
            weight,
            nature: Nature::Equity,
            sector: sector.map(str::to_owned),
        }
    }

    fn fund(isin: &str, value: f64, exposure: Exposure, parts: Vec<Part>) -> Position {
        Position {
            composition: Some(Composition {
                source: "test".into(),
                as_of: Some("2026-12-01".parse().unwrap()),
                exposure,
                parts,
            }),
            ..line(isin, Class::Fund, value, None)
        }
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-6, "{actual} ≠ {expected}");
    }

    #[test]
    fn finds_a_company_through_the_funds() {
        // 8 % directly, and 2.4 %, 3.1 % and 1.8 % of the whole through three funds.
        let book = vec![
            line("APPLE", Class::Stock, 4_000.0, Some("Technologie")),
            fund(
                "F1",
                10_000.0,
                Exposure::Physical,
                vec![part("APPLE", 0.12, None)],
            ),
            fund(
                "F2",
                15_500.0,
                Exposure::Index,
                vec![part("APPLE", 0.10, None)],
            ),
            fund(
                "F3",
                9_000.0,
                Exposure::Physical,
                vec![part("APPLE", 0.10, None)],
            ),
            line("REST", Class::Stock, 11_500.0, None),
        ];
        let inside = exposure(&book);
        assert_eq!(inside.issuers[0].key, "REST");
        let apple = inside
            .issuers
            .iter()
            .find(|one| one.key == "APPLE")
            .unwrap();
        close(apple.total / inside.capital * 100.0, 15.3);
        close(apple.direct, 4_000.0);
        assert_eq!(apple.via.len(), 3);
    }

    #[test]
    fn invents_no_exposure_from_a_guarantee_or_a_swap() {
        let mut swapped = fund(
            "SWAP",
            1_000.0,
            Exposure::Collateral,
            vec![part("APPLE", 0.5, Some("Technologie"))],
        );
        swapped.synthetic = true;
        swapped.fund_sectors = vec![("Technologie".into(), 1.0)];
        assert!(exposure(&[swapped.clone()]).issuers.is_empty());
        assert!(exposure(&[swapped.clone()]).sectors.is_empty());
        // A physical fund with estimated sectors answers for the sectors only.
        let mut physical = line("ETF", Class::Fund, 1_000.0, None);
        physical.fund_sectors = vec![("Santé".into(), 0.6), ("Finance".into(), 0.3)];
        close(exposure(&[physical.clone()]).sector_coverage, 0.9);
        assert_eq!(exposure(&[physical]).issuer_coverage, 0.0);
    }

    #[test]
    fn keeps_a_partial_fund_partial_and_trims_a_rounding() {
        let partial = fund("F", 1_000.0, Exposure::Physical, vec![part("X", 0.4, None)]);
        let inside = exposure(&[partial]);
        close(inside.issuer_coverage, 0.4);
        let rounded = fund(
            "F",
            1_000.0,
            Exposure::Physical,
            vec![part("X", 0.6005, None), part("Y", 0.4003, None)],
        );
        close(exposure(&[rounded]).capital, 1_000.0);
    }
}
