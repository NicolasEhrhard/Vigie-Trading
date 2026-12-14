//! « Et si ? » (PLAN-5 § 5.5): the portfolio cut into disjoint parts, then shocked. Every
//! euro belongs to one part only, so no fall is ever counted twice.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::AppError;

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
fn issuers(positions: &[Position]) -> HashMap<String, String> {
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE", tag = "type", content = "key")]
pub enum Target {
    All,
    Class(Class),
    Sector(String),
    Issuer(String),
    Line(String),
    Cash,
}

impl Target {
    /// The more precise replaces the more general.
    fn level(&self) -> u8 {
        match self {
            Self::Line(_) | Self::Issuer(_) | Self::Cash => 3,
            Self::Sector(_) => 2,
            Self::Class(_) => 1,
            Self::All => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub target: Target,
    pub change_pct: f64,
}

/// A currency hypothesis of the user, on the lines they know to be exposed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fx {
    /// Change of the value of that currency in euros.
    pub change_pct: f64,
    pub isins: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub fx: Vec<Fx>,
    /// Cash typed by the user; left out when absent.
    #[serde(default)]
    pub cash: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineResult {
    pub isin: String,
    pub name: String,
    pub value: f64,
    pub delta: f64,
    /// The part of the line a rule reaches.
    pub touched: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Via {
    pub isin: String,
    pub name: String,
    pub value: f64,
}

/// What one rule reaches, and what a more precise one took from it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleResult {
    /// Held directly.
    pub direct: f64,
    /// Through each fund.
    pub via: Vec<Via>,
    pub identified: f64,
    pub replaced: f64,
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stressed {
    /// Value of the lines priced, cash included when typed.
    pub capital: f64,
    /// Lines nothing prices: the total leaves them out.
    pub unvalued: Vec<String>,
    pub delta: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta_pct: Option<f64>,
    pub after: f64,
    pub lines: Vec<LineResult>,
    pub rules: Vec<RuleResult>,
    /// Value whose content cannot tell whether a sector or issuer rule concerns it.
    pub unknown: f64,
    /// Every rule aims at what was identified: the rest is unchanged by hypothesis.
    pub identified_only: bool,
}

fn invalid(text: impl Into<String>) -> AppError {
    AppError::Invalid(text.into())
}

fn check_change(change: f64) -> Result<(), AppError> {
    if !(change.is_finite() && (-100.0..=1_000.0).contains(&change)) {
        return Err(invalid("Un choc va de −100 % à +1 000 %."));
    }
    Ok(())
}

fn matches(target: &Target, positions: &[Position], slice: &Slice) -> bool {
    let position = &positions[slice.line];
    match target {
        Target::All => true,
        Target::Class(class) => position.class == *class,
        Target::Sector(sector) => slice.sector.as_deref() == Some(sector),
        Target::Issuer(key) => slice.issuer.as_deref() == Some(key),
        Target::Line(isin) => position.isin == *isin,
        Target::Cash => false,
    }
}

fn check(positions: &[Position], slices: &[Slice], request: &Request) -> Result<(), AppError> {
    if request
        .cash
        .is_some_and(|cash| !(cash.is_finite() && cash >= 0.0))
    {
        return Err(invalid("Les liquidités sont un montant positif ou nul."));
    }
    for rule in &request.rules {
        check_change(rule.change_pct)?;
        match &rule.target {
            Target::Line(isin) if !positions.iter().any(|one| one.isin == *isin) => {
                return Err(invalid("Ce titre n'est pas dans le périmètre."));
            }
            Target::Cash if request.cash.is_none() => {
                return Err(invalid("Indique d'abord les liquidités à inclure."));
            }
            _ => {}
        }
    }
    let mut currencies: HashMap<&str, usize> = HashMap::new();
    for fx in &request.fx {
        check_change(fx.change_pct)?;
        for isin in &fx.isins {
            if !positions.iter().any(|one| one.isin == *isin) {
                return Err(invalid("Ce titre n'est pas dans le périmètre."));
            }
            *currencies.entry(isin).or_default() += 1;
        }
    }
    if currencies.values().any(|count| *count > 1) {
        return Err(invalid("Une ligne ne prend qu'une hypothèse de change."));
    }
    // A whole fund and something inside it: the user chooses the level.
    for rule in &request.rules {
        let Target::Line(isin) = &rule.target else {
            continue;
        };
        for other in &request.rules {
            if !matches!(other.target, Target::Issuer(_) | Target::Sector(_)) {
                continue;
            }
            let inside = slices.iter().any(|slice| {
                slice.inside
                    && positions[slice.line].isin == *isin
                    && matches(&other.target, positions, slice)
            });
            if inside {
                let name = &positions
                    .iter()
                    .find(|one| one.isin == *isin)
                    .map_or("ce fonds", |one| &one.name);
                return Err(invalid(format!(
                    "Un choc vise « {name} » en entier et un autre une partie de son contenu : garde l'un des deux niveaux."
                )));
            }
        }
    }
    Ok(())
}

/// The effect of the rules on the positions. Cash stays as it is unless a rule aims at it.
pub fn preview(positions: &[Position], request: &Request) -> Result<Stressed, AppError> {
    let slices = slices(positions);
    check(positions, &slices, request)?;
    let mut lines: BTreeMap<usize, LineResult> = BTreeMap::new();
    let mut rules: Vec<RuleResult> = request
        .rules
        .iter()
        .map(|_| RuleResult {
            direct: 0.0,
            via: Vec::new(),
            identified: 0.0,
            replaced: 0.0,
            delta: 0.0,
        })
        .collect();
    let mut unknown = 0.0;
    let asks_sector = request
        .rules
        .iter()
        .any(|rule| matches!(rule.target, Target::Sector(_)));
    let asks_issuer = request
        .rules
        .iter()
        .any(|rule| matches!(rule.target, Target::Issuer(_)));
    for slice in &slices {
        let position = &positions[slice.line];
        let found: Vec<usize> = request
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| matches(&rule.target, positions, slice))
            .map(|(index, _)| index)
            .collect();
        let level = found
            .iter()
            .map(|&index| request.rules[index].target.level())
            .max();
        let winners: Vec<usize> = found
            .iter()
            .copied()
            .filter(|&index| Some(request.rules[index].target.level()) == level)
            .collect();
        let local = match winners.first() {
            Some(&first) => request.rules[first].change_pct,
            None => 0.0,
        };
        if winners
            .iter()
            .any(|&index| request.rules[index].change_pct != local)
        {
            return Err(invalid(format!(
                "Deux chocs de même niveau se contredisent sur « {} » : garde l'un des deux.",
                position.name
            )));
        }
        let currency = request
            .fx
            .iter()
            .find(|fx| fx.isins.contains(&position.isin))
            .map_or(0.0, |fx| fx.change_pct);
        let change = (1.0 + local / 100.0) * (1.0 + currency / 100.0) - 1.0;
        let delta = slice.value * change;
        let line = lines.entry(slice.line).or_insert_with(|| LineResult {
            isin: position.isin.clone(),
            name: position.name.clone(),
            value: 0.0,
            delta: 0.0,
            touched: 0.0,
        });
        line.value += slice.value;
        line.delta += delta;
        if !winners.is_empty() || currency != 0.0 {
            line.touched += slice.value;
        }
        for &index in &found {
            let result = &mut rules[index];
            if Some(index) != winners.first().copied() {
                result.replaced += slice.value;
                continue;
            }
            result.identified += slice.value;
            result.delta += delta;
            if slice.inside {
                match result.via.iter_mut().find(|via| via.isin == position.isin) {
                    Some(via) => via.value += slice.value,
                    None => result.via.push(Via {
                        isin: position.isin.clone(),
                        name: position.name.clone(),
                        value: slice.value,
                    }),
                }
            } else {
                result.direct += slice.value;
            }
        }
        let blind = (asks_sector && slice.sector.is_none() && position.class != Class::Crypto)
            || (asks_issuer && slice.issuer.is_none() && position.class == Class::Fund);
        if blind && winners.is_empty() {
            unknown += slice.value;
        }
    }
    let cash = request.cash.unwrap_or(0.0);
    let mut delta: f64 = lines.values().map(|line| line.delta).sum();
    for (rule, result) in request.rules.iter().zip(&mut rules) {
        if rule.target == Target::Cash {
            let moved = cash * rule.change_pct / 100.0;
            (result.direct, result.identified, result.delta) = (cash, cash, moved);
            delta += moved;
        }
    }
    let capital = lines.values().map(|line| line.value).sum::<f64>() + cash;
    let mut lines: Vec<LineResult> = lines.into_values().collect();
    lines.sort_by(|a, b| {
        a.delta
            .total_cmp(&b.delta)
            .then(b.value.total_cmp(&a.value))
    });
    Ok(Stressed {
        capital,
        unvalued: positions
            .iter()
            .filter(|position| position.value.is_none())
            .map(|position| position.name.clone())
            .collect(),
        delta,
        delta_pct: (capital > 0.0).then(|| delta / capital * 100.0),
        after: capital + delta,
        lines,
        rules,
        unknown,
        identified_only: !request.rules.is_empty()
            && request
                .rules
                .iter()
                .all(|rule| matches!(rule.target, Target::Issuer(_) | Target::Sector(_))),
    })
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

    fn shock(target: Target, change_pct: f64) -> Request {
        Request {
            rules: vec![Rule { target, change_pct }],
            ..Request::default()
        }
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-6, "{actual} ≠ {expected}");
    }

    fn gives(positions: &[Position], request: &Request, delta: f64, pct: f64) -> Stressed {
        let found = preview(positions, request).unwrap();
        close(found.delta, delta);
        close(found.delta_pct.unwrap(), pct);
        // The lines and the result agree before any rounding.
        let cash: f64 = found
            .rules
            .iter()
            .zip(&request.rules)
            .filter(|(_, rule)| rule.target == Target::Cash)
            .map(|(result, _)| result.delta)
            .sum();
        close(
            found.lines.iter().map(|one| one.delta).sum::<f64>() + cash,
            delta,
        );
        close(
            found.lines.iter().map(|one| one.value).sum::<f64>() + request.cash.unwrap_or(0.0),
            found.capital,
        );
        found
    }

    /// Fifty thousand euros: the independent cases of § 5.5.
    #[test]
    fn gives_the_figures_of_the_independent_cases() {
        let book = vec![
            line("A", Class::Stock, 7_500.0, Some("Santé")),
            line("B", Class::Stock, 20_000.0, Some("Technologie")),
            line("C", Class::Crypto, 4_000.0, None),
            line("D", Class::Fund, 18_500.0, None),
        ];
        gives(
            &book,
            &shock(Target::Line("A".into()), -30.0),
            -2_250.0,
            -4.5,
        );
        gives(
            &book,
            &shock(Target::Sector("Technologie".into()), -20.0),
            -4_000.0,
            -8.0,
        );
        gives(
            &book,
            &shock(Target::Class(Class::Crypto), -50.0),
            -2_000.0,
            -4.0,
        );
        gives(&book, &shock(Target::All, -15.0), -7_500.0, -15.0);
        let smaller = vec![line("A", Class::Stock, 40_000.0, None)];
        let mut with_cash = shock(Target::All, -15.0);
        with_cash.cash = Some(10_000.0);
        let found = gives(&smaller, &with_cash, -6_000.0, -12.0);
        close(found.capital, 50_000.0);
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
        let found = gives(
            &book,
            &shock(Target::Issuer("APPLE".into()), -30.0),
            -2_295.0,
            -4.59,
        );
        assert!(found.identified_only);
        close(found.rules[0].identified, 7_650.0);
        close(found.rules[0].direct, 4_000.0);
        assert_eq!(found.rules[0].via.len(), 3);
        // The nine tenths of each fund the file does not name stay unknown.
        close(
            found.unknown,
            10_000.0 * 0.88 + 15_500.0 * 0.9 + 9_000.0 * 0.9,
        );
        let inside = exposure(&book);
        assert_eq!(inside.issuers[0].key, "REST");
        let apple = inside
            .issuers
            .iter()
            .find(|one| one.key == "APPLE")
            .unwrap();
        close(apple.total / inside.capital * 100.0, 15.3);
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
        let found = preview(
            &[swapped.clone()],
            &shock(Target::Issuer("APPLE".into()), -50.0),
        )
        .unwrap();
        close(found.delta, 0.0);
        close(found.unknown, 1_000.0);
        assert!(exposure(&[swapped.clone()]).issuers.is_empty());
        assert!(exposure(&[swapped.clone()]).sectors.is_empty());
        // A shock on the line itself still applies.
        close(
            preview(&[swapped], &shock(Target::Line("SWAP".into()), -10.0))
                .unwrap()
                .delta,
            -100.0,
        );
        // A physical fund with estimated sectors answers for the sectors only.
        let mut physical = line("ETF", Class::Fund, 1_000.0, None);
        physical.fund_sectors = vec![("Santé".into(), 0.6), ("Finance".into(), 0.3)];
        let found = preview(
            &[physical.clone()],
            &shock(Target::Sector("Santé".into()), -10.0),
        )
        .unwrap();
        close(found.delta, -60.0);
        close(found.unknown, 100.0);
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

    #[test]
    fn lets_the_precise_replace_the_general_and_blocks_contradictions() {
        let book = vec![
            line("A", Class::Stock, 600.0, Some("Technologie")),
            line("B", Class::Stock, 400.0, Some("Santé")),
        ];
        let mut request = shock(Target::All, -10.0);
        request.rules.push(Rule {
            target: Target::Sector("Technologie".into()),
            change_pct: -20.0,
        });
        request.rules.push(Rule {
            target: Target::Line("A".into()),
            change_pct: -30.0,
        });
        let found = gives(&book, &request, -220.0, -22.0);
        close(found.rules[0].replaced, 600.0);
        close(found.rules[1].replaced, 600.0);
        close(found.rules[2].identified, 600.0);
        assert!(!found.identified_only);
        let mut clash = shock(Target::Line("A".into()), -10.0);
        clash.rules.push(Rule {
            target: Target::Issuer("A".into()),
            change_pct: -20.0,
        });
        assert!(preview(&book, &clash).is_err());
        // The same figure twice is no contradiction, and is applied once.
        clash.rules[1].change_pct = -10.0;
        close(preview(&book, &clash).unwrap().delta, -60.0);
        // A whole fund and a company inside it.
        let funded = vec![fund(
            "F",
            1_000.0,
            Exposure::Physical,
            vec![part("A", 0.5, None)],
        )];
        let mut two = shock(Target::Line("F".into()), -10.0);
        two.rules.push(Rule {
            target: Target::Issuer("A".into()),
            change_pct: -10.0,
        });
        assert!(preview(&funded, &two).is_err());
    }

    #[test]
    fn composes_a_currency_with_the_local_move() {
        let book = vec![
            line("A", Class::Stock, 1_000.0, None),
            line("B", Class::Stock, 1_000.0, None),
        ];
        let mut request = shock(Target::All, -10.0);
        request.fx = vec![Fx {
            change_pct: -5.0,
            isins: vec!["A".into()],
        }];
        // (1 − 10 %) × (1 − 5 %) − 1 = −14.5 %.
        gives(&book, &request, -245.0, -12.25);
        request.fx.push(Fx {
            change_pct: 3.0,
            isins: vec!["A".into()],
        });
        assert!(preview(&book, &request).is_err());
    }

    #[test]
    fn stands_an_empty_portfolio_and_refuses_the_impossible() {
        let found = preview(&[], &shock(Target::All, -10.0)).unwrap();
        assert_eq!(
            (found.capital, found.delta, found.delta_pct),
            (0.0, 0.0, None)
        );
        let mut unpriced = line("A", Class::Stock, 0.0, None);
        unpriced.value = None;
        let found = preview(
            &[unpriced, line("B", Class::Stock, 100.0, None)],
            &shock(Target::All, -10.0),
        )
        .unwrap();
        assert_eq!(found.unvalued, ["A"]);
        close(found.capital, 100.0);
        let book = vec![line("A", Class::Stock, 100.0, None)];
        for change in [-101.0, f64::NAN, f64::INFINITY] {
            assert!(preview(&book, &shock(Target::All, change)).is_err());
        }
        assert!(preview(&book, &shock(Target::Line("Z".into()), -1.0)).is_err());
        assert!(preview(&book, &shock(Target::Cash, -1.0)).is_err());
        close(
            preview(&book, &shock(Target::All, -100.0)).unwrap().after,
            0.0,
        );
    }
}

// ---- Historical windows (PLAN-5 § 5.6) ----

/// Days a window may start or end away from a close, and the widest hole inside it.
const EDGE_DAYS: i64 = 10;
const HOLE_DAYS: i64 = 15;

/// The closes of one line, in its own currency.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub closes: BTreeMap<NaiveDate, f64>,
    /// Units of that currency for one euro; `None` when the closes are already in euros.
    pub per_euro: Option<BTreeMap<NaiveDate, f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replayed {
    pub isin: String,
    pub name: String,
    pub weight_pct: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_pct: Option<f64>,
    /// Points of the whole portfolio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contribution: Option<f64>,
    /// Why the line is left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replay {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Share of today's value the window covers, in percent.
    pub covered_pct: f64,
    /// Points of the portfolio brought by the covered lines alone.
    pub contribution: f64,
    pub lines: Vec<Replayed>,
}

/// The close at or just before `day`.
fn close_at(series: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<(NaiveDate, f64)> {
    let (&found, &value) = series.range(..=day).next_back()?;
    ((day - found).num_days() <= EDGE_DAYS && value > 0.0).then_some((found, value))
}

fn window_return(history: &History, from: NaiveDate, to: NaiveDate) -> Result<f64, &'static str> {
    let first = history
        .closes
        .keys()
        .next()
        .ok_or("aucun historique de cours")?;
    if *first > from {
        return Err("aucun cours au début de la période");
    }
    let (start_day, start) = close_at(&history.closes, from).ok_or("cours manquants au début")?;
    let (end_day, end) = close_at(&history.closes, to).ok_or("cours manquants à la fin")?;
    let mut before = start_day;
    for (&day, _) in history.closes.range(start_day..=end_day) {
        if (day - before).num_days() > HOLE_DAYS {
            return Err("trou dans les cours");
        }
        before = day;
    }
    let mut ratio = end / start;
    if let Some(rates) = &history.per_euro {
        let (_, then) = close_at(rates, start_day).ok_or("pas de taux de change au début")?;
        let (_, after) = close_at(rates, end_day).ok_or("pas de taux de change à la fin")?;
        ratio *= then / after;
    }
    Ok(ratio - 1.0)
}

/// Today's composition over a past window: weights frozen at the start, no rebalancing, no
/// line of substitution. The price of a fund is used as it is, never its content.
pub fn replay(
    positions: &[Position],
    histories: &HashMap<String, History>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Replay, AppError> {
    if from >= to {
        return Err(invalid("La période doit finir après son début."));
    }
    let total: f64 = positions.iter().filter_map(|one| one.value).sum();
    let mut lines = Vec::new();
    let (mut covered, mut contribution) = (0.0, 0.0);
    for position in positions {
        let Some(value) = position.value else {
            continue;
        };
        let weight = if total > 0.0 { value / total } else { 0.0 };
        let found = histories
            .get(&position.isin)
            .ok_or("aucun historique de cours")
            .and_then(|history| window_return(history, from, to));
        if let Ok(change) = found {
            covered += weight;
            contribution += weight * change;
        }
        lines.push(Replayed {
            isin: position.isin.clone(),
            name: position.name.clone(),
            weight_pct: weight * 100.0,
            return_pct: found.ok().map(|change| change * 100.0),
            contribution: found.ok().map(|change| weight * change * 100.0),
            reason: found.err(),
        });
    }
    lines.sort_by(|a, b| b.weight_pct.total_cmp(&a.weight_pct));
    Ok(Replay {
        from,
        to,
        covered_pct: covered * 100.0,
        contribution: contribution * 100.0,
        lines,
    })
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn line(isin: &str, value: f64) -> Position {
        Position {
            isin: isin.into(),
            name: isin.into(),
            class: Class::Stock,
            value: Some(value),
            sector: None,
            composition: None,
            fund_sectors: Vec::new(),
            synthetic: false,
        }
    }

    /// A close every week from `from` to `to`, going from `start` to `end`.
    fn weekly(from: &str, to: &str, start: f64, end: f64) -> BTreeMap<NaiveDate, f64> {
        let (from, to) = (day(from), day(to));
        let mut series = BTreeMap::new();
        let mut at = from;
        while at < to {
            series.insert(at, start);
            at = at + chrono::Days::new(7);
        }
        series.insert(to, end);
        series
    }

    #[test]
    fn keeps_a_later_listing_out_and_shows_the_coverage() {
        let book = vec![line("OLD", 600.0), line("NEW", 400.0)];
        let histories = HashMap::from([
            (
                "OLD".to_string(),
                History {
                    closes: weekly("2007-12-28", "2008-12-31", 100.0, 80.0),
                    per_euro: None,
                },
            ),
            (
                "NEW".to_string(),
                History {
                    closes: weekly("2015-01-02", "2016-01-01", 10.0, 20.0),
                    per_euro: None,
                },
            ),
        ]);
        let found = replay(&book, &histories, day("2008-01-01"), day("2008-12-31")).unwrap();
        assert!((found.covered_pct - 60.0).abs() < 1e-9);
        assert!((found.contribution + 12.0).abs() < 1e-9);
        let new = found.lines.iter().find(|one| one.isin == "NEW").unwrap();
        assert_eq!(new.return_pct, None);
        assert_eq!(new.reason, Some("aucun cours au début de la période"));
    }

    #[test]
    fn converts_with_the_rate_of_each_end_and_sees_a_hole() {
        let book = vec![line("US", 100.0)];
        // Flat in dollars while the euro goes from 1.00 to 1.25 dollar: a fifth lost.
        let history = History {
            closes: weekly("2021-12-31", "2022-12-30", 50.0, 50.0),
            per_euro: Some(weekly("2021-12-31", "2022-12-30", 1.0, 1.25)),
        };
        let histories = HashMap::from([("US".to_string(), history.clone())]);
        let found = replay(&book, &histories, day("2022-01-01"), day("2022-12-31")).unwrap();
        assert!((found.contribution + 20.0).abs() < 1e-9);
        let mut holed = history;
        holed
            .closes
            .retain(|at, _| *at < day("2022-03-01") || *at > day("2022-05-01"));
        let histories = HashMap::from([("US".to_string(), holed)]);
        let found = replay(&book, &histories, day("2022-01-01"), day("2022-12-31")).unwrap();
        assert_eq!(found.lines[0].reason, Some("trou dans les cours"));
        assert_eq!(found.covered_pct, 0.0);
        assert!(replay(&book, &HashMap::new(), day("2022-01-01"), day("2022-01-01")).is_err());
    }
}
