//! The check of PLAN-17 (lots 160 and 161): does a real account give what the calculator needs?
//! It reads through `IgClient` like the application, writes nothing, and its report holds no
//! amount, size, name of market nor identifier: the person can copy it as it is.
//!
//! Only the person runs it, because it opens a session with their identifiers (`docs/ig.md`).

use std::collections::BTreeSet;

use super::models::{MarketCurrency, MarketRules, OpenPosition};
use super::IgClient;
use crate::domain::leverage::{gains_agree, Holding, Side};
use crate::error::AppError;

/// A public market, for an account without a position.
const SEARCHED: &str = "CAC 40";
/// The days of the year replayed (PLAN-17 D17).
const DAYS: u32 = 250;

/// An error without the figures it may quote from an answer.
fn told(error: &AppError) -> String {
    let text = error.to_string();
    if !matches!(error, AppError::Invalid(_)) {
        return text;
    }
    text.chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

fn yes(answer: bool) -> &'static str {
    if answer {
        "oui"
    } else {
        "NON"
    }
}

fn shown(figure: Option<f64>) -> String {
    figure.map_or("absent".into(), |figure| figure.to_string())
}

/// `part` in percent of `whole`: a rate, not an amount.
fn percent(part: Option<f64>, whole: f64) -> String {
    match part {
        Some(part) if whole.abs() > 0.0 => format!("{:.1} %", part / whole * 100.0),
        _ => "incalculable".into(),
    }
}

fn gain(line: &OpenPosition) -> Option<f64> {
    let deal = &line.position;
    Holding {
        side: if deal.direction == "BUY" {
            Side::Buy
        } else {
            Side::Sell
        },
        size: deal.size,
        open_level: deal.level,
        contract_size: deal.contract_size.unwrap_or(1.0),
        currency: &deal.currency,
        bid: line.market.bid,
        offer: line.market.offer,
    }
    .running_gain()
}

/// The margin of a position in its own currency. With the bands, each part of the size takes
/// the rate of its band; without, the whole takes the rate of the market.
fn margin(line: &OpenPosition, rules: &MarketRules, by_bands: bool) -> Option<f64> {
    let deal = &line.position;
    let price = (line.market.bid? + line.market.offer?) / 2.0;
    let unit = price * deal.contract_size.unwrap_or(1.0);
    if rules.instrument.margin_factor_unit.as_deref() != Some("PERCENTAGE") {
        return None;
    }
    let bands = rules.instrument.margin_deposit_bands.as_deref();
    match bands.filter(|bands| by_bands && !bands.is_empty()) {
        Some(bands) => bands.iter().try_fold(0.0, |sum, band| {
            let from = band.min.unwrap_or(0.0);
            let to = band.max.unwrap_or(f64::INFINITY).min(deal.size);
            Some(sum + (to - from).max(0.0) * unit * band.margin? / 100.0)
        }),
        None => Some(deal.size * unit * rules.instrument.margin_factor? / 100.0),
    }
}

type Conversion = (&'static str, fn(&MarketCurrency) -> Option<f64>);

/// The ways a rate of IG might turn a currency into the one of the account: which one is right
/// is what the check tells.
const CONVERSIONS: [Conversion; 4] = [
    ("x baseExchangeRate", |c| c.base_exchange_rate),
    ("/ baseExchangeRate", |c| Some(1.0 / c.base_exchange_rate?)),
    ("x exchangeRate", |c| c.exchange_rate),
    ("/ exchangeRate", |c| Some(1.0 / c.exchange_rate?)),
];

pub async fn report(client: &IgClient) -> Result<String, AppError> {
    let mut out = vec!["=== Contrôle IG : aucun montant, aucun identifiant ===".to_owned()];
    let mut accounts = Vec::new();
    for account in client.accounts().await?.accounts {
        if !matches!(account.account_type.as_str(), "CFD" | "SPREADBET") {
            out.push(format!("Compte {} : laissé de côté", account.account_type));
            continue;
        }
        let lines = client.positions(&account.account_id).await?.positions;
        accounts.push((account, lines));
    }

    let searched = match client.search(SEARCHED).await {
        Ok(found) => {
            out.push(format!(
                "Recherche de « {SEARCHED} » : {} marché(s)",
                found.len()
            ));
            found.into_iter().next().map(|market| market.epic)
        }
        Err(error) => {
            out.push(format!("Recherche : ÉCHEC, {}", told(&error)));
            None
        }
    };
    let held: BTreeSet<String> = accounts
        .iter()
        .flat_map(|(_, lines)| lines.iter().map(|line| line.market.epic.clone()))
        .collect();
    let mut epics: Vec<String> = held.iter().cloned().collect();
    epics.extend(searched.clone().filter(|epic| !held.contains(epic)));

    let mut rules = Vec::new();
    if !epics.is_empty() {
        match client.market_rules(&epics).await {
            Ok(found) => rules = found,
            Err(error) => out.push(format!("Règles des marchés : ÉCHEC, {}", told(&error))),
        }
    }
    let rules_of = |epic: &str| rules.iter().find(|rules| rules.instrument.epic == epic);
    let described = |rules: Option<&MarketRules>| {
        rules.map_or("règles absentes".to_owned(), |rules| {
            let minimum = rules
                .dealing_rules
                .as_ref()
                .and_then(|dealing| dealing.min_deal_size.as_ref());
            format!(
                "taux {} {}, {} tranche(s), taille minimale {} {}",
                shown(rules.instrument.margin_factor),
                rules
                    .instrument
                    .margin_factor_unit
                    .as_deref()
                    .unwrap_or("?"),
                rules
                    .instrument
                    .margin_deposit_bands
                    .as_ref()
                    .map_or(0, Vec::len),
                shown(minimum.and_then(|rule| rule.value)),
                minimum.and_then(|rule| rule.unit.as_deref()).unwrap_or("?"),
            )
        })
    };
    if let Some(epic) = &searched {
        out.push(format!("Marché cherché : {}", described(rules_of(epic))));
    }

    for (number, (account, lines)) in accounts.iter().enumerate() {
        out.push(format!(
            "\nCompte {} : {}, {}, {} position(s)",
            number + 1,
            account.account_type,
            account.currency,
            lines.len()
        ));
        for (index, line) in lines.iter().enumerate() {
            let deal = &line.position;
            out.push(format!(
                "  Position {} : {}, devise {}, contrat {}, stop {}{} ; {}",
                index + 1,
                line.market.instrument_type.as_deref().unwrap_or("type ?"),
                deal.currency,
                if deal.contract_size.is_some() {
                    "donné"
                } else {
                    "absent"
                },
                if deal.stop_level.is_some() {
                    "oui"
                } else {
                    "non"
                },
                if deal.controlled_risk == Some(true) {
                    " (garanti)"
                } else {
                    ""
                },
                described(rules_of(&line.market.epic)),
            ));
        }
        if lines.is_empty() {
            continue;
        }
        let foreign = lines
            .iter()
            .any(|line| line.position.currency != account.currency);
        let tried = if foreign {
            &CONVERSIONS[..]
        } else {
            &CONVERSIONS[..1]
        };
        for (name, convert) in tried {
            let rate = |line: &OpenPosition| {
                if line.position.currency == account.currency {
                    return Some(1.0);
                }
                rules_of(&line.market.epic)?
                    .instrument
                    .currencies
                    .as_ref()?
                    .iter()
                    .find(|c| c.code.as_deref() == Some(line.position.currency.as_str()))
                    .and_then(convert)
            };
            let total = |of: &dyn Fn(&OpenPosition) -> Option<f64>| {
                lines
                    .iter()
                    .try_fold(0.0, |sum, line| Some(sum + of(line)? * rate(line)?))
            };
            let gains = total(&gain);
            let flat = total(&|line| margin(line, rules_of(&line.market.epic)?, false));
            let bands = total(&|line| margin(line, rules_of(&line.market.epic)?, true));
            out.push(format!(
                "  {} : gains identiques à IG {} ; marge calculée = {} de celle d'IG (par tranches {})",
                if foreign { *name } else { "Sans change" },
                gains.map_or("incalculable", |gains| yes(gains_agree(
                    gains,
                    account.balance.profit_loss
                ))),
                percent(flat, account.balance.deposit),
                percent(bands, account.balance.deposit),
            ));
        }
    }

    out.push(String::new());
    if let Some(epic) = held.iter().next().or(searched.as_ref()) {
        match client.history_with_allowance(epic, "DAY", DAYS).await {
            Ok((days, allowance)) => {
                out.push(format!(
                    "Historique : {} séance(s) rendue(s) sur {DAYS} demandées",
                    days.len()
                ));
                out.push(allowance.map_or("Quota : absent".into(), |quota| {
                    format!(
                        "Quota : {} points restants sur {}, remis à neuf dans {} jour(s)",
                        shown(quota.remaining_allowance),
                        shown(quota.total_allowance),
                        shown(
                            quota
                                .allowance_expiry
                                .map(|seconds| (seconds / 8_640.0).round() / 10.0)
                        ),
                    )
                }));
            }
            Err(error) => out.push(format!("Historique : ÉCHEC, {}", told(&error))),
        }
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ig::faux_serveur::{FauxServeur, Reply};
    use crate::ig::link::Vault;
    use crate::ig::{base_url, http_client, Credentials, Settings};
    use std::time::Duration;

    fn text_of(file: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ig-samples");
        std::fs::read_to_string(path.join(file)).unwrap()
    }

    /// The report over the samples, with the accounts and the positions given.
    async fn checked(accounts: &str, positions: &str, rules: &str) -> (String, FauxServeur) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let server = FauxServeur::standard().await;
        server.route("GET", "/accounts", vec![Reply::json(200, accounts)]);
        server.route(
            "GET",
            "/positions",
            vec![
                Reply::json(200, positions),
                Reply::json(200, r#"{"positions":[]}"#),
            ],
        );
        server.route(
            "GET",
            "/markets",
            vec![
                Reply::sample(200, "market-search.json"),
                Reply::json(200, rules),
            ],
        );
        let client = IgClient::with_settings(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            &server.url,
            Credentials {
                api_key: "CLE-FICTIVE".into(),
                identifier: "identifiant-fictif".into(),
                password: "mot-de-passe-fictif".into(),
                account: None,
            },
            Settings {
                calls_per_minute: 1000,
                quota_wait: Duration::from_millis(1),
            },
        );
        (report(&client).await.unwrap(), server)
    }

    #[tokio::test]
    async fn the_report_compares_the_margin_and_the_gains_and_tells_no_amount() {
        // 2 x 7600.5 x 5 % + 10 x 49.1 x 20 % = 858.25.
        let accounts = text_of("accounts.json").replace("1250.5", "858.25");
        let (text, server) = checked(
            &accounts,
            &text_of("positions.json"),
            &text_of("market-rules.json"),
        )
        .await;
        assert!(
            text.contains(
                "gains identiques à IG oui ; marge calculée = 100.0 % de celle d'IG (par tranches 100.0 %)"
            ),
            "{text}"
        );
        assert!(text.contains("taux 5 PERCENTAGE, 2 tranche(s), taille minimale 0.5 POINTS"));
        assert!(text.contains("9997 points restants sur 10000, remis à neuf dans 7 jour(s)"));
        for secret in [
            "10000.0",
            "858",
            "208",
            "8569",
            "AAAAA",
            "BBBBB",
            "DIAAA",
            "7500",
            "7600",
            "FICTIF",
            "fictif",
            "Spread bet",
        ] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        // Only reads, but for the session.
        for call in server.seen() {
            assert!(call.method == "GET" || call.path == "/session", "{call:?}");
        }
    }

    #[tokio::test]
    async fn a_position_in_another_currency_tells_which_rate_is_right() {
        // The purchase is in dollars, worth 0.8 each: 760.05 x 0.8 + 98.2, and 200 x 0.8 + 8.
        let accounts = text_of("accounts.json")
            .replace("1250.5", "706.24")
            .replace("208.0", "168.0");
        let positions =
            text_of("positions.json").replacen(r#""currency": "EUR""#, r#""currency": "USD""#, 1);
        let rules = text_of("market-rules.json").replacen(
            r#""code": "EUR", "symbol": "E", "baseExchangeRate": 1.0, "exchangeRate": 1.0"#,
            r#""code": "USD", "symbol": "$", "baseExchangeRate": 1.25, "exchangeRate": 0.5"#,
            1,
        );
        let (text, _server) = checked(&accounts, &positions, &rules).await;
        let right: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("gains identiques à IG oui"))
            .collect();
        assert_eq!(right.len(), 1, "{text}");
        assert!(right[0].contains("/ baseExchangeRate"), "{text}");
        assert!(right[0].contains("= 100.0 %"), "{text}");
    }

    #[tokio::test]
    async fn a_market_without_a_rate_is_told_and_not_guessed() {
        let rules = text_of("market-rules.json").replace("marginFactor\"", "autre\"");
        let (text, _server) = checked(
            &text_of("accounts.json"),
            &text_of("positions.json"),
            &rules,
        )
        .await;
        assert!(text.contains("taux absent"), "{text}");
        assert!(text.contains("marge calculée = incalculable"), "{text}");
    }

    /// Run by the person alone: it opens a session with the identifiers Vigie keeps.
    #[tokio::test]
    #[ignore = "reads the real account: only its owner runs it (docs/ig.md)"]
    async fn controle_ig_reel() {
        assert_eq!(
            std::env::var("VIGIE_CONTROLE_IG").as_deref(),
            Ok("oui"),
            "à lancer seulement par la personne : voir docs/ig.md"
        );
        let _ = rustls::crypto::ring::default_provider().install_default();
        let Some((credentials, environment)) = crate::secrets::IgVault.load().unwrap() else {
            println!("Aucun identifiant IG gardé par Vigie sur cette machine.");
            return;
        };
        let client = IgClient::new(http_client().unwrap(), &base_url(environment), credentials);
        match report(&client).await {
            Ok(text) => println!("\n{text}\n"),
            Err(error) => println!("\nContrôle arrêté : {}\n", told(&error)),
        }
    }
}
