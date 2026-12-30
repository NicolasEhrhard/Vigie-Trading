//! IG, a leveraged broker read by its official API (PLAN-9). It translates what `ig::IgClient`
//! reads into the types of `broker/model.rs` and sends nothing itself (`ig/read_only.rs` checks).
//!
//! It is not yet a variant of `Connector`: the synchronisation of a leveraged connection comes
//! with the connection itself (PLAN-9, lot 99). Until then nothing calls it but its tests.

use chrono::{NaiveDate, NaiveDateTime};

use super::model::{
    Direction, LevAccountsRead, LevBrokerAccount, LevBrokerOperation, LevBrokerPosition,
    LevFigures, LevFound, LevHoldings, LevKind, LevMarket, LevOperationsRead, LevQuote, LevRules,
};
use crate::domain::classify::Flow;
use crate::domain::margin::Band;
use crate::error::AppError;
use crate::ig::models::{amount_of, size_of, MarketRules, Transaction};
use crate::ig::IgClient;
use crate::market::candles::Candle;

/// IG's `transactionType` for a closed position: written in the language of the account.
const CLOSED: [&str; 2] = ["DEAL", "ORDRE"];
/// A credit and a debit of the account. Not a deposit and a withdrawal by themselves: IG writes
/// its fees, its interests and the premiums of the options under them too.
const CREDIT: &str = "DEPO";
const DEBIT: &str = "WITH";
/// The dividend adjustments and the charges for a service (charts).
const DIVIDEND: &str = "DIVIDEND";
const CHARGE: &str = "CHART";

/// The start of the line of a premium of a barrier option, before the name of the option.
const PREMIUMS: [&str; 4] = [
    "Option premium received ",
    "Option premium paid ",
    "Prime option payée ",
    "Prime option reçue ",
];
/// The starts of the names of the money the person moves in or out of IG.
const CASH: [&str; 10] = [
    "Paiement par carte",
    "Card payment",
    "Apple Pay",
    "Google Pay",
    "Paypal",
    "Retourné sur la carte",
    "Returned to card",
    "Virement",
    "Dépôt de fonds",
    "Retrait de fonds",
];
/// The starts of the names of the money moved between two accounts of the same person.
const TRANSFERS: [&str; 2] = ["Funds Transfer", "Transfert de fonds"];

/// What a line of the history of IG is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// A closed position.
    Closed,
    /// The premium of a barrier option, paid or received.
    Premium,
    Dividend,
    /// Money put into IG or taken out of it.
    Cash,
    /// Money moved between two accounts.
    Transfer,
    /// Financing, interests, commissions, taxes, corrections.
    Fee,
}

/// The category of a line, from its type and its name; `None` for a type this version has not
/// seen. The names are those of a real account (`docs/ig.md`).
pub fn category_of(broker_type: &str, name: &str) -> Option<Category> {
    let starts = |all: &[&str]| all.iter().any(|start| name.starts_with(start));
    match broker_type {
        kind if CLOSED.contains(&kind) => Some(Category::Closed),
        CREDIT | DEBIT if starts(&PREMIUMS) => Some(Category::Premium),
        CREDIT | DEBIT if starts(&CASH) => Some(Category::Cash),
        CREDIT | DEBIT if starts(&TRANSFERS) => Some(Category::Transfer),
        CREDIT | DEBIT | CHARGE => Some(Category::Fee),
        DIVIDEND => Some(Category::Dividend),
        _ => None,
    }
}

/// The name of a market without the rate of exchange IG writes after it, which would make one
/// market of each conversion.
pub fn without_rate(name: &str) -> &str {
    [" converted at ", " Converti à ", " converti à "]
        .iter()
        .fold(name, |name, mark| name.split(mark).next().unwrap_or(name))
        .trim()
}

/// The name of the option a premium is for, without the words around it.
pub fn option_of(name: &str) -> &str {
    let rest = PREMIUMS
        .iter()
        .find_map(|start| name.strip_prefix(start))
        .unwrap_or(name);
    without_rate(rest)
}

/// What an operation of IG is for the calculations; `None` for a type this version has not seen.
pub fn flow_of(broker_type: &str, name: &str, amount: f64) -> Option<Flow> {
    Some(match category_of(broker_type, name)? {
        Category::Closed => Flow::None,
        Category::Cash | Category::Transfer if amount < 0.0 => Flow::Withdrawal,
        Category::Cash | Category::Transfer => Flow::Deposit,
        Category::Premium | Category::Dividend | Category::Fee => Flow::Other,
    })
}

/// The contract of a leveraged connector, over a client.
#[derive(Clone, Copy)]
pub struct Ig<'a> {
    pub client: &'a IgClient,
}

fn rules_of(rules: &MarketRules) -> LevRules {
    let market = &rules.instrument;
    let bands: Option<Vec<Band>> = match market.margin_deposit_bands.as_deref() {
        Some(bands) if !bands.is_empty() => bands
            .iter()
            .map(|band| {
                Some(Band {
                    min: band.min.unwrap_or(0.0),
                    max: band.max,
                    rate: band.margin?,
                })
            })
            .collect(),
        _ => market.margin_factor.map(|rate| {
            vec![Band {
                min: 0.0,
                max: None,
                rate,
            }]
        }),
    };
    let percent = market.margin_factor_unit.as_deref() == Some("PERCENTAGE");
    let currencies = market.currencies.as_deref().unwrap_or_default();
    let usual = currencies
        .iter()
        .find(|currency| currency.is_default == Some(true))
        .or(match currencies {
            [only] => Some(only),
            _ => None,
        });
    LevRules {
        epic: market.epic.clone(),
        bands: bands.filter(|_| percent).unwrap_or_default(),
        min_size: rules
            .dealing_rules
            .as_ref()
            .and_then(|dealing| dealing.min_deal_size.as_ref())
            .and_then(|rule| rule.value),
        contract_size: market.contract_size.filter(|size| *size > 0.0),
        currency: usual.and_then(|currency| currency.code.clone()),
    }
}

impl Ig<'_> {
    /// The accounts of the client, with their figures. A type of account other than a CFD or a
    /// spread bet (shares dealing, an ISA) is not read: it is reported in `unknown`.
    pub async fn accounts(&self) -> Result<LevAccountsRead, AppError> {
        let mut read = LevAccountsRead::default();
        for account in self.client.accounts().await?.accounts {
            let kind = match account.account_type.as_str() {
                "CFD" => LevKind::Cfd,
                "SPREADBET" => LevKind::SpreadBet,
                other => {
                    read.unknown.push(other.to_owned());
                    continue;
                }
            };
            read.accounts.push(LevBrokerAccount {
                external_id: account.account_id,
                kind,
                label: account.account_name,
                currency: account.currency,
                figures: LevFigures {
                    balance: account.balance.balance,
                    deposit: account.balance.deposit,
                    profit_loss: account.balance.profit_loss,
                    available: account.balance.available,
                },
            });
        }
        Ok(read)
    }

    /// The open positions of one account, each with the price of its market.
    pub async fn positions(&self, account: &str) -> Result<LevHoldings, AppError> {
        let mut read = LevHoldings::default();
        for line in self.client.positions(account).await?.positions {
            let deal = line.position;
            let market = line.market;
            let direction = match deal.direction.as_str() {
                "BUY" => Direction::Buy,
                "SELL" => Direction::Sell,
                other => {
                    read.problems.push(format!(
                        "Position {} : sens inconnu « {other} »",
                        deal.deal_id
                    ));
                    continue;
                }
            };
            read.positions.push(LevBrokerPosition {
                opened_at: deal.created_date_utc.as_deref().and_then(utc_seconds),
                deal_id: deal.deal_id,
                direction,
                size: deal.size,
                open_level: deal.level,
                currency: deal.currency,
                contract_size: deal.contract_size.unwrap_or(1.0),
                stop_level: deal.stop_level,
                limit_level: deal.limit_level,
                quote: LevQuote {
                    epic: market.epic.clone(),
                    bid: market.bid,
                    offer: market.offer,
                    status: market.market_status,
                    day_change: market.percentage_change,
                },
                epic: market.epic,
                name: market.instrument_name,
                market_kind: market.instrument_type,
            });
        }
        Ok(read)
    }

    /// The history of one account between two days. `currency` is the one of the account: IG
    /// writes the amounts with a mark (`E`, `£`) that is not an ISO code.
    pub async fn operations(
        &self,
        account: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<LevOperationsRead, AppError> {
        let mut read = LevOperationsRead::default();
        for line in self.client.transactions(account, from, to).await? {
            match operation_of(&line) {
                Ok((operation, known)) => {
                    if !known {
                        read.unknown_types.insert(operation.broker_type.clone());
                    }
                    read.operations.push(operation);
                }
                Err(problem) => read.problems.push(problem),
            }
        }
        Ok(read)
    }

    /// The last `points` candles of a market at one of IG's resolutions, the oldest first. A
    /// price of a candle is the middle of what it could be sold and bought at. A point without
    /// a time or a price is left out: nothing is made up.
    pub async fn candles(
        &self,
        epic: &str,
        resolution: &str,
        points: u32,
    ) -> Result<Vec<Candle>, AppError> {
        let mut candles: Vec<Candle> = self
            .client
            .history(epic, resolution, points)
            .await?
            .iter()
            .filter_map(|point| {
                Some(Candle {
                    t: point.snapshot_time_utc.as_deref().and_then(utc_seconds)?,
                    o: point.open_price.middle()?,
                    h: point.high_price.middle()?,
                    l: point.low_price.middle()?,
                    c: point.close_price.middle()?,
                    v: point.last_traded_volume.unwrap_or(0.0),
                })
            })
            .collect();
        candles.sort_by_key(|candle| candle.t);
        candles.dedup_by_key(|candle| candle.t);
        Ok(candles)
    }

    /// What IG asks for some markets. A rate that is not in percent is not read.
    pub async fn rules(&self, epics: &[String]) -> Result<Vec<LevRules>, AppError> {
        let found = self.client.market_rules(epics).await?;
        Ok(found.into_iter().map(|market| rules_of(&market)).collect())
    }

    /// The markets whose name holds a text, in the order of IG.
    pub async fn search(&self, text: &str) -> Result<Vec<LevFound>, AppError> {
        let found = self.client.search(text).await?;
        Ok(found
            .into_iter()
            .map(|market| LevFound {
                epic: market.epic,
                name: market.instrument_name,
                kind: market.instrument_type,
                expiry: market.expiry.filter(|expiry| expiry.trim() != "-"),
            })
            .collect())
    }

    /// One market, held or not; `None` when IG does not know it.
    pub async fn market(&self, epic: &str) -> Result<Option<LevMarket>, AppError> {
        let found = self.client.market_rules(&[epic.to_owned()]).await?;
        Ok(found
            .into_iter()
            .find(|market| market.instrument.epic == epic)
            .map(|market| {
                let rules = rules_of(&market);
                let snapshot = market.snapshot;
                LevMarket {
                    name: market.instrument.name.unwrap_or_else(|| epic.to_owned()),
                    kind: market.instrument.kind,
                    rules,
                    quote: LevQuote {
                        epic: epic.to_owned(),
                        bid: snapshot.as_ref().and_then(|snapshot| snapshot.bid),
                        offer: snapshot.as_ref().and_then(|snapshot| snapshot.offer),
                        day_change: snapshot
                            .as_ref()
                            .and_then(|snapshot| snapshot.percentage_change),
                        status: snapshot.and_then(|snapshot| snapshot.market_status),
                    },
                }
            }))
    }

    /// The prices of some markets.
    pub async fn prices(&self, epics: &[String]) -> Result<Vec<LevQuote>, AppError> {
        Ok(self
            .client
            .markets(epics)
            .await?
            .into_iter()
            .map(|market| LevQuote {
                epic: market.instrument.epic,
                bid: market.snapshot.bid,
                offer: market.snapshot.offer,
                status: market.snapshot.market_status,
                day_change: market.snapshot.percentage_change,
            })
            .collect())
    }
}

/// Unix seconds of a UTC time written `2026-12-10T08:30:00`.
fn utc_seconds(text: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|time| time.and_utc().timestamp())
}

/// An operation of Vigie from a line of the history, and whether its type is a known one. A line
/// that cannot be read is told as a problem, never dropped silently.
fn operation_of(line: &Transaction) -> Result<(LevBrokerOperation, bool), String> {
    let reference = &line.reference;
    let ts = utc_seconds(&line.date_utc).ok_or_else(|| {
        format!(
            "Opération {reference} : date illisible « {} »",
            line.date_utc
        )
    })?;
    let amount = amount_of(&line.profit_and_loss).ok_or_else(|| {
        format!(
            "Opération {reference} : montant illisible « {} »",
            line.profit_and_loss
        )
    })?;
    let level = |text: &Option<String>| text.as_deref().and_then(|text| text.parse::<f64>().ok());
    let known = flow_of(&line.transaction_type, &line.instrument_name, amount);
    let operation = LevBrokerOperation {
        id: reference.clone(),
        ts,
        flow: known.unwrap_or(Flow::Other),
        broker_type: line.transaction_type.clone(),
        instrument_name: Some(line.instrument_name.clone()).filter(|name| !name.is_empty()),
        size: line.size.as_deref().and_then(size_of),
        open_level: level(&line.open_level),
        close_level: level(&line.close_level),
        amount,
        raw: serde_json::to_string(line).unwrap_or_else(|_| "{}".to_owned()),
    };
    Ok((operation, known.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ig::faux_serveur::{FauxServeur, Reply};
    use crate::ig::{Credentials, Settings};
    use std::time::Duration;

    fn client(server: &FauxServeur) -> IgClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        IgClient::with_settings(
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
        )
    }

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[tokio::test]
    async fn the_rules_of_a_market_give_its_bands_or_its_single_rate() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/markets",
            vec![Reply::sample(200, "market-rules.json")],
        );
        let client = client(&server);
        let rules = Ig { client: &client }.rules(&["X".into()]).await.unwrap();
        let bands = |index: usize| -> Vec<(f64, Option<f64>, f64)> {
            let bands = rules[index].bands.iter();
            bands.map(|band| (band.min, band.max, band.rate)).collect()
        };
        assert_eq!(bands(0), [(0.0, Some(100.0), 5.0), (100.0, None, 10.0)]);
        assert_eq!(bands(1), [(0.0, None, 20.0)]);
        assert_eq!(rules[0].min_size, Some(0.5));
        assert_eq!(
            (rules[0].contract_size, rules[0].currency.as_deref()),
            (Some(1.0), Some("EUR"))
        );
        assert!(server.seen().last().unwrap().query.contains("filter=ALL"));
    }

    #[tokio::test]
    async fn the_accounts_come_with_their_type_and_their_figures() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let read = Ig { client: &client }.accounts().await.unwrap();
        assert!(read.unknown.is_empty());
        assert_eq!(read.accounts.len(), 2);
        let first = &read.accounts[0];
        assert_eq!(first.external_id, "AAAAA");
        assert_eq!(first.kind, LevKind::SpreadBet);
        assert_eq!(first.currency, "EUR");
        assert_eq!(first.figures.balance, 10000.0);
        assert_eq!(first.figures.deposit, 1250.5);
        assert_eq!(first.figures.profit_loss, 208.0);
        assert_eq!(read.accounts[1].kind, LevKind::Cfd);
    }

    #[tokio::test]
    async fn an_account_of_another_type_is_reported_not_read() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/accounts",
            vec![Reply::json(
                200,
                r#"{"accounts":[
                  {"accountId":"P1","accountName":"Actions","accountType":"PHYSICAL","balance":{"balance":1,"deposit":0,"profitLoss":0,"available":1},"currency":"EUR"},
                  {"accountId":"C1","accountName":"CFD","accountType":"CFD","balance":{"balance":2,"deposit":0,"profitLoss":0,"available":2},"currency":"EUR"}]}"#,
            )],
        );
        let client = client(&server);
        let read = Ig { client: &client }.accounts().await.unwrap();
        assert_eq!(read.unknown, ["PHYSICAL"]);
        assert_eq!(read.accounts.len(), 1);
        assert_eq!(read.accounts[0].external_id, "C1");
    }

    #[tokio::test]
    async fn the_positions_carry_their_direction_their_level_and_their_price() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let read = Ig { client: &client }.positions("AAAAA").await.unwrap();
        assert!(read.problems.is_empty());
        assert_eq!(read.positions.len(), 2);
        let bought = &read.positions[0];
        assert_eq!(bought.direction, Direction::Buy);
        assert_eq!((bought.size, bought.open_level), (2.0, 7500.0));
        assert_eq!(bought.epic, "XX.D.FICTIF.A.IP");
        assert_eq!(bought.market_kind.as_deref(), Some("INDICES"));
        assert_eq!(bought.quote.bid, Some(7600.0));
        assert_eq!(bought.opened_at, Some(1_796_891_400));
        let sold = &read.positions[1];
        assert_eq!(sold.direction, Direction::Sell);
        assert_eq!(sold.quote.offer, Some(49.2));
        assert_eq!(sold.contract_size, 1.0);
    }

    #[tokio::test]
    async fn a_position_of_an_unknown_direction_is_a_problem_not_a_guess() {
        let server = FauxServeur::standard().await;
        let broken = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/ig-samples/positions.json"),
        )
        .unwrap()
        .replacen("\"direction\": \"BUY\"", "\"direction\": \"LONG\"", 1);
        server.route("GET", "/positions", vec![Reply::json(200, &broken)]);
        let client = client(&server);
        let read = Ig { client: &client }.positions("AAAAA").await.unwrap();
        assert_eq!(read.positions.len(), 1);
        assert_eq!(read.problems.len(), 1);
        assert!(read.problems[0].contains("LONG"), "{:?}", read.problems);
    }

    #[tokio::test]
    async fn the_history_gives_gains_deposits_and_withdrawals_with_their_sign() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let read = Ig { client: &client }
            .operations("AAAAA", day("2026-12-01"), day("2026-12-18"))
            .await
            .unwrap();
        assert!(read.unknown_types.is_empty() && read.problems.is_empty());
        let by_id = |id: &str| read.operations.iter().find(|o| o.id == id).unwrap();
        let deal = by_id("AAAAAAA1");
        assert_eq!((deal.flow, deal.broker_type.as_str()), (Flow::None, "DEAL"));
        assert_eq!(deal.amount, 125.5);
        assert_eq!(deal.size, Some(5.0));
        assert_eq!(
            (deal.open_level, deal.close_level),
            (Some(7480.0), Some(7505.1))
        );
        assert_eq!(deal.instrument_name.as_deref(), Some("Marché fictif A"));
        assert_eq!(deal.ts, 1_796_824_931);
        let deposit = by_id("AAAAAAA2");
        assert_eq!(
            (deposit.flow, deposit.amount, deposit.size),
            (Flow::Deposit, 1000.0, None)
        );
        let withdrawal = by_id("AAAAAAA3");
        assert_eq!(
            (withdrawal.flow, withdrawal.amount),
            (Flow::Withdrawal, -200.0)
        );
        // What the broker said is kept, for audit.
        assert!(deal.raw.contains("\"reference\":\"AAAAAAA1\""));
    }

    #[tokio::test]
    async fn an_unknown_type_is_kept_as_other_and_reported() {
        let server = FauxServeur::standard().await;
        let line = |reference: &str, kind: &str, date: &str, amount: &str| {
            format!(
                r#"{{"dateUtc":"{date}","instrumentName":"Frais","profitAndLoss":"{amount}","transactionType":"{kind}","reference":"{reference}","cashTransaction":true}}"#
            )
        };
        let body = format!(
            r#"{{"transactions":[{},{},{}]}}"#,
            line("F1", "CHRG", "2026-12-02T10:00:00", "E-1.50"),
            line("F2", "DEAL", "pas une date", "E1.00"),
            line("F3", "DEAL", "2026-12-02T10:00:00", "rien")
        );
        server.route(
            "GET",
            "/history/transactions",
            vec![Reply::json(200, &body)],
        );
        let client = client(&server);
        let read = Ig { client: &client }
            .operations("AAAAA", day("2026-12-01"), day("2026-12-18"))
            .await
            .unwrap();
        assert_eq!(read.operations.len(), 1);
        assert_eq!(read.operations[0].flow, Flow::Other);
        assert_eq!(read.operations[0].amount, -1.5);
        assert_eq!(read.unknown_types.iter().collect::<Vec<_>>(), ["CHRG"]);
        // The two lines that could not be read are told, not dropped silently.
        assert_eq!(read.problems.len(), 2);
        assert!(read.problems[0].contains("F2") && read.problems[1].contains("F3"));
    }

    #[tokio::test]
    async fn the_prices_of_some_markets_come_back_by_their_code() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let quotes = Ig { client: &client }
            .prices(&[
                "XX.D.FICTIF.A.IP".to_owned(),
                "XX.D.FICTIF.B.CASH".to_owned(),
            ])
            .await
            .unwrap();
        assert_eq!(quotes.len(), 2);
        assert_eq!(quotes[0].epic, "XX.D.FICTIF.A.IP");
        assert_eq!(quotes[0].bid, Some(7600.0));
        assert_eq!(quotes[1].status.as_deref(), Some("EDITS_ONLY"));
    }

    #[test]
    fn a_credit_or_a_debit_is_told_by_its_name() {
        let of = |kind: &str, name: &str| category_of(kind, name).unwrap();
        assert_eq!(of("ORDRE", "Marché fictif"), Category::Closed);
        assert_eq!(of("DEPO", "Paiement par carte"), Category::Cash);
        assert_eq!(of("WITH", "Paypal withdrawal"), Category::Cash);
        assert_eq!(of("DEPO", "Apple Pay Deposit ****0000"), Category::Cash);
        assert_eq!(of("WITH", "Funds Transfer from Fictif"), Category::Transfer);
        assert_eq!(of("WITH", "Daily Admin Fee - Marché fictif"), Category::Fee);
        assert_eq!(of("WITH", "Fictif COMM DIAAAA"), Category::Fee);
        assert_eq!(
            of("DEPO", "Option premium received Fictif"),
            Category::Premium
        );
        assert_eq!(
            option_of("Prime option payée Fictif Achat à 10 Converti à 0.9"),
            "Fictif Achat à 10"
        );
        assert_eq!(flow_of("WITH", "Long Interest", -1.0), Some(Flow::Other));
        assert_eq!(
            flow_of("DEPO", "Paiement par carte", 1.0),
            Some(Flow::Deposit)
        );
        assert_eq!(flow_of("DEAL", "", 1.0), Some(Flow::None));
        assert_eq!(flow_of("CHRG", "", 1.0), None);
    }
    #[tokio::test]
    async fn the_candles_are_the_middle_of_the_two_prices() {
        let server = FauxServeur::standard().await;
        let client = client(&server);
        let candles = Ig { client: &client }
            .candles("XX.D.FICTIF.A.IP", "DAY", 3)
            .await
            .unwrap();
        assert_eq!(candles.len(), 3);
        let last = &candles[2];
        assert_eq!(
            (last.o, last.h, last.l, last.c, last.v),
            (7560.0, 7620.0, 7540.0, 7600.0, 900.0)
        );
        let asked = server.seen().into_iter().next_back().unwrap();
        assert_eq!(asked.method, "GET");
        assert_eq!(asked.path, "/prices/XX.D.FICTIF.A.IP");
        assert_eq!(asked.header("version"), Some("3"));
        assert_eq!(asked.query, "resolution=DAY&max=3&pageSize=3&pageNumber=1");
    }

    #[tokio::test]
    async fn a_spent_quota_of_history_is_said_at_once_and_a_strange_code_is_refused() {
        let server = FauxServeur::standard().await;
        server.route(
            "GET",
            "/prices/XX.D.FICTIF.A.IP",
            vec![Reply::json(
                403,
                r#"{"errorCode":"error.public-api.exceeded-account-historical-data-allowance"}"#,
            )],
        );
        let client = client(&server);
        let ig = Ig { client: &client };
        let refused = ig.candles("XX.D.FICTIF.A.IP", "DAY", 3).await.unwrap_err();
        assert!(refused.to_string().contains(crate::ig::HISTORY_SPENT));
        let prices = |server: &FauxServeur| {
            server
                .seen()
                .iter()
                .filter(|seen| seen.path.starts_with("/prices"))
                .count()
        };
        // Asked once: waiting would give nothing more.
        assert_eq!(prices(&server), 1);
        assert!(ig.candles("../accounts", "DAY", 3).await.is_err());
        assert_eq!(prices(&server), 1);
    }
}
