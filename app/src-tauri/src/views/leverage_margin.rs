//! The margin page of a leveraged connection (PLAN-12, D14): per account, its capital and what
//! is held of it, what a move against every market would cost, and the exposure of each market.
//!
//! It says nothing of a forced close: Vigie does not know the rule applied to the account. An
//! account whose exposure is unknown (another currency, a market without a price) has no move
//! and no market rather than wrong ones.

use serde::Serialize;
use tauri::State;

use super::leverage::{leverage_at, LeverageAccount};
use crate::db::Db;
use crate::domain::leverage as figures;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginShock {
    pub percent: f64,
    pub loss: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining: Option<f64>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginMarket {
    pub name: String,
    pub exposure: f64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginAccount {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capital: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    /// The margin over the capital, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_share: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<f64>,
    /// Empty when the account has no position, or when its exposure is unknown.
    pub shocks: Vec<MarginShock>,
    /// The largest first; the positions of one market are added.
    pub markets: Vec<MarginMarket>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarginView {
    pub accounts: Vec<MarginAccount>,
}

fn markets_of(account: &LeverageAccount) -> Vec<MarginMarket> {
    // By the code of the market: two markets can bear the same name.
    let mut found: Vec<(&str, MarginMarket)> = Vec::new();
    for position in &account.positions {
        let Some(exposure) = position.exposure else {
            continue;
        };
        match found.iter_mut().find(|(epic, _)| *epic == position.epic) {
            Some((_, market)) => market.exposure += exposure,
            None => found.push((
                &position.epic,
                MarginMarket {
                    name: position.name.clone(),
                    exposure,
                },
            )),
        }
    }
    let mut markets: Vec<MarginMarket> = found.into_iter().map(|(_, market)| market).collect();
    markets.sort_by(|a, b| b.exposure.total_cmp(&a.exposure));
    markets
}

fn margin_of(account: LeverageAccount) -> MarginAccount {
    let held = account.exposure.filter(|_| !account.positions.is_empty());
    let shocks = held
        .map(|exposure| {
            figures::shocks(exposure, account.capital)
                .map(|shock| MarginShock {
                    percent: shock.percent,
                    loss: shock.loss,
                    remaining: shock.remaining,
                })
                .to_vec()
        })
        .unwrap_or_default();
    let markets = held.map(|_| markets_of(&account)).unwrap_or_default();
    MarginAccount {
        margin_share: account
            .margin
            .zip(account.capital)
            .and_then(|(margin, capital)| figures::margin_share(margin, capital)),
        id: account.id,
        label: account.label,
        kind: account.kind,
        currency: account.currency,
        as_of: account.as_of,
        capital: account.capital,
        margin: account.margin,
        available: account.available,
        exposure: account.exposure,
        shocks,
        markets,
    }
}

pub(crate) async fn margin_at(db: &Db, connection: &str) -> Result<MarginView, AppError> {
    let view = leverage_at(db, connection).await?;
    Ok(MarginView {
        accounts: view.accounts.into_iter().map(margin_of).collect(),
    })
}

#[tauri::command]
pub async fn leverage_margin(
    state: State<'_, AppState>,
    connection: String,
) -> Result<MarginView, AppError> {
    margin_at(&state.db, &connection).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::leverage::LeveragePosition;

    fn position(epic: &str, name: &str, exposure: Option<f64>) -> LeveragePosition {
        LeveragePosition {
            deal_id: String::new(),
            name: name.into(),
            epic: epic.into(),
            side: "BUY".into(),
            size: 1.0,
            open_level: 1.0,
            price: None,
            gain: None,
            exposure,
            currency: "EUR".into(),
            opened_at: None,
            stop_level: None,
            limit_level: None,
            day_change: None,
            closed: false,
        }
    }

    fn account(exposure: Option<f64>, positions: Vec<LeveragePosition>) -> LeverageAccount {
        LeverageAccount {
            id: "ig:A".into(),
            label: "Compte A".into(),
            kind: "CFD".into(),
            currency: "EUR".into(),
            as_of: Some(500),
            capital: Some(10_000.0),
            running_gain: Some(0.0),
            margin: Some(2_000.0),
            available: Some(8_000.0),
            exposure,
            leverage: None,
            gains_agree: None,
            positions,
        }
    }

    #[test]
    fn the_positions_of_a_market_are_added_and_the_largest_market_comes_first() {
        let one = margin_of(account(
            Some(20_000.0),
            vec![
                position("A", "Marché fictif A", Some(3_000.0)),
                position("B", "Marché fictif B", Some(12_000.0)),
                position("A", "Marché fictif A", Some(5_000.0)),
            ],
        ));
        let markets: Vec<(&str, f64)> = one
            .markets
            .iter()
            .map(|market| (market.name.as_str(), market.exposure))
            .collect();
        assert_eq!(
            markets,
            [("Marché fictif B", 12_000.0), ("Marché fictif A", 8_000.0)]
        );
        assert_eq!(one.margin_share, Some(20.0));
        assert_eq!(one.shocks.len(), 3);
        assert_eq!(
            (one.shocks[2].loss, one.shocks[2].remaining),
            (1_000.0, Some(9_000.0))
        );
    }

    #[test]
    fn an_unknown_exposure_gives_no_move_and_no_market() {
        let one = margin_of(account(
            None,
            vec![
                position("A", "Marché fictif A", Some(3_000.0)),
                position("B", "Marché fictif B", None),
            ],
        ));
        assert!(one.shocks.is_empty() && one.markets.is_empty());
        // The figures of the broker stand.
        assert_eq!(
            (one.capital, one.margin_share),
            (Some(10_000.0), Some(20.0))
        );
    }

    #[test]
    fn without_a_position_there_is_nothing_to_move() {
        let one = margin_of(account(Some(0.0), vec![]));
        assert!(one.shocks.is_empty() && one.markets.is_empty());
    }
}
