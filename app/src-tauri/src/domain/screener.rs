//! The Screener (maquettes/screener.html, C): companies in plain words, each with five marks.
//! The figures are those of the last twelve months; the marks are thresholds, not an advice.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::lookthrough::yahoo_sector;

/// One line of an exchange, as read from Yahoo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub symbol: String,
    pub name: String,
    /// The sector, in French.
    pub sector: String,
    /// Worth on the market, in euros, roughly: only good to sort.
    pub cap: f64,
    /// Euros exchanged in a day, roughly: tells the main exchange of a company.
    pub turnover: f64,
    /// Profit for 100 of sales.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    /// Change of the sales over a year, in %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growth: Option<f64>,
    /// Change of the profit per share over a year, in %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profit_growth: Option<f64>,
    /// Net debt in years of operating profit (EBITDA); negative with more cash than debts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debt_years: Option<f64>,
    /// The operating profit is a loss: the sign of `debt_years` is then reversed.
    pub operating_loss: bool,
    /// Price in years of profit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per: Option<f64>,
    /// Yearly dividend, in % of the price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dividend: Option<f64>,
    /// Years in a row the dividend has risen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dividend_years: Option<u32>,
}

/// An exchange that is read, and what is asked of it.
pub struct Place {
    /// Code of Yahoo.
    pub code: &'static str,
    pub region: &'static str,
    pub label: &'static str,
    pub zone: Zone,
    /// Smallest worth kept, in the unit Yahoo filters on.
    pub min_cap: f64,
    /// Smallest number of shares exchanged in a day.
    pub min_volume: f64,
    /// Euros for one unit of the worth, and of the price. Rounded: only used to compare sizes.
    pub cap_rate: f64,
    pub price_rate: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Zone {
    France,
    /// The euro area without France.
    Euro,
    Europe,
    Us,
}

const fn place(
    code: &'static str,
    region: &'static str,
    label: &'static str,
    zone: Zone,
    min_cap: f64,
    rate: f64,
) -> Place {
    Place {
        code,
        region,
        label,
        zone,
        min_cap,
        min_volume: 0.0,
        cap_rate: rate,
        price_rate: rate,
    }
}

/// The biggest places first: they fill the screen soonest.
pub const PLACES: [Place; 15] = [
    place("PAR", "fr", "Paris", Zone::France, 1e9, 1.0),
    place("NYQ", "us", "New York", Zone::Us, 5e9, 0.9),
    place("NMS", "us", "Nasdaq", Zone::Us, 5e9, 0.9),
    Place {
        // Francfort and London also list, almost without trades, the shares of the whole world.
        min_volume: 3_000.0,
        ..place("GER", "de", "Francfort", Zone::Euro, 1e9, 1.0)
    },
    place("AMS", "nl", "Amsterdam", Zone::Euro, 1e9, 1.0),
    place("MIL", "it", "Milan", Zone::Euro, 1e9, 1.0),
    place("MCE", "es", "Madrid", Zone::Euro, 1e9, 1.0),
    place("BRU", "be", "Bruxelles", Zone::Euro, 1e9, 1.0),
    place("HEL", "fi", "Helsinki", Zone::Euro, 1e9, 1.0),
    place("LIS", "pt", "Lisbonne", Zone::Euro, 1e9, 1.0),
    Place {
        min_volume: 50_000.0,
        // London quotes in pence.
        ..place("LSE", "gb", "Londres", Zone::Europe, 1e9, 0.0115)
    },
    place("EBS", "ch", "Zurich", Zone::Europe, 1e9, 1.07),
    place("STO", "se", "Stockholm", Zone::Europe, 11e9, 0.09),
    place("CPH", "dk", "Copenhague", Zone::Europe, 7.5e9, 0.134),
    place("OSL", "no", "Oslo", Zone::Europe, 11e9, 0.086),
];

pub fn place_of(code: &str) -> Option<&'static Place> {
    PLACES.iter().find(|place| place.code == code)
}

/// Euros a day under which a line of Francfort or London is a mere copy of a foreign share.
const MIN_TURNOVER: f64 = 300_000.0;
/// A European line is preferred to the American one of the same company from this share of its
/// trades.
const EUROPEAN_SHARE: f64 = 0.1;

/// The lines of an answer and how many the search has in all; `None` when it is not one.
pub fn read_page(place: &Place, answer: &str) -> Option<(usize, usize, Vec<Line>)> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    let result = answer.pointer("/finance/result/0")?;
    let total = usize::try_from(result.get("total")?.as_u64()?).ok()?;
    let records = result.get("records")?.as_array()?;
    let lines = records.iter().filter_map(|r| line(place, r)).collect();
    Some((total, records.len(), lines))
}

/// Bonds and funds listed among the shares have no sector or no sales: they are left out.
fn line(place: &Place, record: &Value) -> Option<Line> {
    let text = |key: &str| record.get(key).and_then(Value::as_str);
    let number = |key: &str| {
        record
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
    };
    number("totalRevenueLtm").filter(|sales| *sales > 0.0)?;
    let turnover = number("regularMarketPrice").unwrap_or(0.0)
        * place.price_rate
        * number("avgDailyVol3m").unwrap_or(0.0);
    if place.min_volume > 0.0 && turnover < MIN_TURNOVER {
        return None;
    }
    let symbol = text("ticker")?;
    // « 0R24.L »: the shares of other countries that London copies, under garbled names.
    if place.code == "LSE" && symbol.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(Line {
        symbol: symbol.to_owned(),
        name: short_name(text("companyName")?),
        sector: yahoo_sector(text("sector")?)?.to_owned(),
        cap: number("marketCap")? * place.cap_rate,
        turnover,
        // More profit than sales: a holding, whose margin says nothing.
        margin: number("netIncomeMarginPercentLtm").filter(|margin| *margin <= 100.0),
        growth: number("totalRevenue1YrGrowthPercentLtm"),
        profit_growth: number("epsGrowthPercentLtm"),
        debt_years: number("netDebtEbitdaLtm"),
        operating_loss: number("ebitdaLtm").is_some_and(|profit| profit <= 0.0),
        per: number("peRatioLtm").filter(|per| *per > 0.0),
        dividend: number("forwardDividendYieldPercent"),
        dividend_years: number("consecutiveYearsOfDividendGrowthCount").map(|years| years as u32),
    })
}

/// Legal forms at the end of a name, longest first where one ends another.
const FORMS: [&str; 37] = [
    "société en commandite par actions",
    "public limited company",
    "société européenne",
    "aktiengesellschaft",
    "société anonyme",
    "& co. kgaa",
    "& co kgaa",
    "corporation",
    "incorporated",
    "(publ)",
    "limited",
    "p.l.c.",
    "s.p.a.",
    "s.a.",
    "n.v.",
    "s.e.",
    "a/s",
    "corp.",
    "kgaa",
    "gmbh",
    "asa",
    "inc.",
    "ltd.",
    "oyj",
    "plc",
    "spa",
    "inc",
    "ltd",
    "co.",
    "ag",
    "ab",
    "sa",
    "se",
    "nv",
    "&",
    ",",
    "-",
];

/// « Siemens Aktiengesellschaft » is « Siemens »: easier to read, and to search.
fn short_name(name: &str) -> String {
    let mut short = name.trim();
    'again: loop {
        for form in FORMS {
            let Some(cut) = short.len().checked_sub(form.len()) else {
                continue;
            };
            if cut == 0 || !short.is_char_boundary(cut) {
                continue;
            }
            let (start, end) = short.split_at(cut);
            let apart = start.ends_with([' ', ',']) || form == ",";
            if apart && end.to_lowercase() == form && !start.trim().is_empty() {
                short = start.trim_end();
                continue 'again;
            }
        }
        return short.to_owned();
    }
}

/// What a company is recognised by from one exchange to the other.
fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The figures of a company are the same on every exchange, to the last digit: they join the
/// names an exchange cuts short (« MICRON TECH »).
fn figures(line: &Line) -> Option<[u64; 3]> {
    Some([
        line.margin?.to_bits(),
        line.growth?.to_bits(),
        line.profit_growth?.to_bits(),
    ])
}

/// From 1 (weak) to 3 (strong); 0 when the figure is not known.
fn mark(strong: bool, fair: bool) -> u8 {
    if strong {
        3
    } else if fair {
        2
    } else {
        1
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Marks {
    pub profit: u8,
    pub growth: u8,
    pub solid: u8,
    pub price: u8,
    pub dividend: u8,
}

pub fn marks(line: &Line) -> Marks {
    let loss = line.margin.is_some_and(|margin| margin <= 0.0);
    Marks {
        profit: line.margin.map_or(0, |m| mark(m >= 15.0, m >= 5.0)),
        growth: line.growth.map_or(0, |g| mark(g >= 8.0, g > 0.0)),
        solid: line.debt_years.map_or(0, |years| {
            if line.operating_loss {
                // Never strong while the business loses money.
                mark(false, years >= 0.0)
            } else {
                mark(years < 1.0, years <= 3.0)
            }
        }),
        price: match line.per {
            Some(per) => mark(per <= 14.0, per <= 22.0),
            // No profit to compare the price with.
            None => u8::from(loss),
        },
        dividend: line.dividend.map_or(0, |rate| {
            mark(
                rate >= 3.0 && line.dividend_years.unwrap_or(0) >= 3,
                rate >= 1.0,
            )
        }),
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Company {
    #[serde(flatten)]
    pub line: Line,
    pub place: &'static str,
    pub zone: Zone,
    pub marks: Marks,
    /// Its symbols on every exchange read.
    #[serde(skip)]
    pub symbols: Vec<String>,
}

/// One entry per company, on its main exchange, the biggest first.
pub fn companies(lines: Vec<(&'static Place, Line)>) -> Vec<Company> {
    let mut groups: Vec<Vec<(&'static Place, Line)>> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut by_figures: HashMap<[u64; 3], usize> = HashMap::new();
    for (place, line) in lines {
        let (name, figures) = (key(&line.name), figures(&line));
        let known = by_name
            .get(&name)
            .or_else(|| figures.and_then(|figures| by_figures.get(&figures)));
        let index = known.copied().unwrap_or(groups.len());
        if index == groups.len() {
            groups.push(Vec::new());
        }
        by_name.insert(name, index);
        if let Some(figures) = figures {
            by_figures.entry(figures).or_insert(index);
        }
        groups[index].push((place, line));
    }
    let mut list: Vec<Company> = groups
        .into_iter()
        .filter_map(|group| {
            let symbols = group.iter().map(|(_, line)| line.symbol.clone()).collect();
            let best = |american: bool| {
                group
                    .iter()
                    .filter(|(place, _)| (place.zone == Zone::Us) == american)
                    .max_by(|(_, a), (_, b)| a.turnover.total_cmp(&b.turnover))
            };
            let (place, line) = match (best(false), best(true)) {
                (Some(home), Some(us)) if home.1.turnover < EUROPEAN_SHARE * us.1.turnover => us,
                (Some(home), _) => home,
                (None, us) => us?,
            };
            Some(Company {
                marks: marks(line),
                line: line.clone(),
                place: place.label,
                zone: place.zone,
                symbols,
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b.line
            .cap
            .total_cmp(&a.line.cap)
            .then_with(|| a.line.symbol.cmp(&b.line.symbol))
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARIS: &str = include_str!("../../../docs/yahoo-samples/screener-PAR.json");

    fn sample() -> Line {
        Line {
            symbol: "X".into(),
            name: "Exemple".into(),
            sector: "Industrie".into(),
            cap: 1e9,
            turnover: 1e6,
            margin: Some(16.0),
            growth: Some(9.0),
            profit_growth: Some(3.0),
            debt_years: Some(0.5),
            operating_loss: false,
            per: Some(12.0),
            dividend: Some(3.5),
            dividend_years: Some(4),
        }
    }

    fn on(code: &str, symbol: &str, name: &str, turnover: f64) -> (&'static Place, Line) {
        let line = Line {
            symbol: symbol.into(),
            name: name.into(),
            turnover,
            // Its own to each company, as the figures also tell them apart.
            margin: Some(name.len() as f64),
            ..sample()
        };
        (place_of(code).unwrap(), line)
    }

    #[test]
    fn reads_the_companies_and_leaves_the_bonds_out() {
        let (total, read, lines) = read_page(place_of("PAR").unwrap(), PARIS).unwrap();
        assert_eq!((total, read), (146, 3));
        // The first record is a bond of Crédit Agricole, without a sector.
        let names: Vec<_> = lines.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["TotalEnergies", "Kering"]);
        assert_eq!(lines[0].margin, Some(10.4558));
        assert_eq!(lines[0].sector, "Énergie");
        assert_eq!(lines[1].per, None);
    }

    #[test]
    fn an_error_of_yahoo_is_not_an_empty_exchange() {
        let error = r#"{"finance":{"result":null,"error":{"code":"internal-error"}}}"#;
        assert!(read_page(&PLACES[0], error).is_none());
        assert!(read_page(&PLACES[0], "<html>").is_none());
    }

    #[test]
    fn names_lose_their_legal_form() {
        for (full, short) in [
            ("Siemens Aktiengesellschaft", "Siemens"),
            ("Henkel AG & Co. KGaA", "Henkel"),
            ("ASML Holding N.V.", "ASML Holding"),
            ("Meta Platforms, Inc.", "Meta Platforms"),
            (
                "LVMH Moët Hennessy - Louis Vuitton, Société Européenne",
                "LVMH Moët Hennessy - Louis Vuitton",
            ),
            ("Novo Nordisk A/S", "Novo Nordisk"),
            ("Visa", "Visa"),
            ("SES S.A.", "SES"),
            ("AG", "AG"),
        ] {
            assert_eq!(short_name(full), short);
        }
    }

    #[test]
    fn a_company_shows_once_on_its_main_exchange() {
        let list = companies(vec![
            on("GER", "ASME.DE", "ASML Holding", 7e6),
            on("NMS", "ASML", "ASML Holding", 2e9),
            on("AMS", "ASML.AS", "ASML Holding", 9e8),
            on("GER", "APC.DE", "Apple", 7e6),
            on("NMS", "AAPL", "Apple", 1e10),
        ]);
        let mut shown: Vec<_> = list
            .iter()
            .map(|c| (c.line.symbol.as_str(), c.symbols.len()))
            .collect();
        shown.sort_unstable();
        assert_eq!(shown, [("AAPL", 2), ("ASML.AS", 3)]);
    }

    #[test]
    fn the_same_figures_join_a_name_cut_short() {
        let mut short = on("EBS", "MU.SW", "MICRON TECH", 1e5);
        let full = on("NMS", "MU", "Micron Technology", 1e10);
        short.1.margin = full.1.margin;
        let list = companies(vec![short, full]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].line.symbol, "MU");
    }

    #[test]
    fn marks_follow_the_thresholds() {
        let strong = Marks {
            profit: 3,
            growth: 3,
            solid: 3,
            price: 3,
            dividend: 3,
        };
        assert_eq!(marks(&sample()), strong);
        let fair = Line {
            margin: Some(5.0),
            growth: Some(0.1),
            debt_years: Some(3.0),
            per: Some(22.0),
            dividend_years: Some(2),
            ..sample()
        };
        let all = marks(&fair);
        assert_eq!(
            [all.profit, all.growth, all.solid, all.price, all.dividend],
            [2; 5]
        );
    }

    #[test]
    fn a_loss_is_weak_and_an_unknown_figure_is_not() {
        let losing = Line {
            margin: Some(-4.0),
            per: None,
            // Debts over a loss: the ratio is negative, as if there were none.
            debt_years: Some(-6.0),
            operating_loss: true,
            ..sample()
        };
        let all = marks(&losing);
        assert_eq!((all.profit, all.solid, all.price), (1, 1, 1));
        let bank = Line {
            debt_years: None,
            per: None,
            ..sample()
        };
        let all = marks(&bank);
        assert_eq!((all.solid, all.price), (0, 0));
        let cash_but_losing = Line {
            debt_years: Some(4.0),
            ..losing
        };
        assert_eq!(marks(&cash_but_losing).solid, 2);
    }
}
