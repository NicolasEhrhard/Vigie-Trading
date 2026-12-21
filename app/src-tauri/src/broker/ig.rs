//! IG, a leveraged broker read by its official API (PLAN-9). It translates what `ig::IgClient`
//! reads into the types of `broker/model.rs` and sends nothing itself (`ig/read_only.rs` checks).
//!
//! It is not yet a variant of `Connector`: the synchronisation of a leveraged connection comes
//! with the connection itself (PLAN-9, lot 99). Until then nothing calls it but its tests.

use chrono::{NaiveDate, NaiveDateTime};

use super::model::{
    Direction, LevAccountsRead, LevBrokerAccount, LevBrokerOperation, LevBrokerPosition,
    LevFigures, LevHoldings, LevKind, LevOperationsRead, LevQuote,
};
use crate::domain::classify::Flow;
use crate::error::AppError;
use crate::ig::models::{amount_of, size_of, Transaction};
use crate::ig::IgClient;

/// IG's `transactionType` for a closed position.
const DEAL: &str = "DEAL";
/// A deposit and a withdrawal of cash.
const DEPOSIT: &str = "DEPO";
const WITHDRAWAL: &str = "WITH";

/// What an operation of IG is for the calculations; `None` for a type this version has not seen
/// (PLAN-9 § 4, `docs/ig.md`: the types are to confirm on a real account).
pub fn flow_of(broker_type: &str) -> Option<Flow> {
    match broker_type {
        DEAL => Some(Flow::None),
        DEPOSIT => Some(Flow::Deposit),
        WITHDRAWAL => Some(Flow::Withdrawal),
        _ => None,
    }
}

/// The contract of a leveraged connector, over a client.
#[derive(Clone, Copy)]
pub struct Ig<'a> {
    pub client: &'a IgClient,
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
                quote: LevQuote {
                    epic: market.epic.clone(),
                    bid: market.bid,
                    offer: market.offer,
                    status: market.market_status,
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
    let known = flow_of(&line.transaction_type);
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
    fn the_flow_of_each_type_is_the_one_the_calculations_expect() {
        assert_eq!(flow_of("DEAL"), Some(Flow::None));
        assert_eq!(flow_of("DEPO"), Some(Flow::Deposit));
        assert_eq!(flow_of("WITH"), Some(Flow::Withdrawal));
        assert_eq!(flow_of("CHRG"), None);
    }
}
