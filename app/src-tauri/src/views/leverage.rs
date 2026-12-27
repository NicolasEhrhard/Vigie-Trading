//! What the screens show of a leveraged connection (PLAN-9, lot 100): per account, its capital,
//! its gains in progress, its margin, its exposure and its leverage, then its positions.
//!
//! The capital is what the account is worth; the exposure and the leverage are shown apart and
//! never added to it (D5). The gain of an account is the one the broker gives; the gain of a
//! position is the one Vigie computes (D6), and an account whose positions cannot be added
//! (another currency, a market without a price) has no exposure and no computed gain rather than
//! a wrong one.

use serde::Serialize;
use tauri::State;

use crate::db::leverage::{self, LevAccount, LevBalance, LevPosition, LevPrice};
use crate::db::Db;
use crate::domain::leverage::{self as figures, Holding, Side};
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeveragePosition {
    pub deal_id: String,
    /// The name of the market; its code at the broker when the name is not known.
    pub name: String,
    pub epic: String,
    /// `BUY` or `SELL`.
    pub side: String,
    pub size: f64,
    pub open_level: f64,
    /// The price the position would be closed at (the bid of a purchase, the offer of a sale).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    /// The gain or loss in progress, in the currency of the position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    /// What the position is worth at the market; for the margin page only.
    #[serde(skip)]
    pub exposure: Option<f64>,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<i64>,
    /// Where the broker closes the position by itself, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit_level: Option<f64>,
    /// The move of the day of the market, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day_change: Option<f64>,
    /// The market is not traded at the moment.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeverageAccount {
    pub id: String,
    pub label: String,
    /// `CFD` or `SPREADBET`.
    pub kind: String,
    pub currency: String,
    /// When its figures were read; absent before the first read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    /// The funds plus the gains in progress: what the account is worth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capital: Option<f64>,
    /// The gains and losses in progress, as the broker says them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running_gain: Option<f64>,
    /// What the open positions hold as a margin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f64>,
    /// What can still be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<f64>,
    /// What the positions are worth at the market. Not money of the person, never in a total.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<f64>,
    /// The exposure over the capital.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leverage: Option<f64>,
    /// Whether the gain Vigie computes from the positions falls on the one of the broker;
    /// absent when the positions cannot be added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gains_agree: Option<bool>,
    pub positions: Vec<LeveragePosition>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeverageView {
    pub accounts: Vec<LeverageAccount>,
}

/// What is read for one account, before it is worked out.
struct Stored {
    account: LevAccount,
    balance: Option<LevBalance>,
    positions: Vec<(LevPosition, Option<String>, Option<LevPrice>)>,
}

fn holding<'a>(position: &'a LevPosition, price: Option<&LevPrice>) -> Option<Holding<'a>> {
    Some(Holding {
        side: Side::of(&position.direction)?,
        size: position.size,
        open_level: position.open_level,
        contract_size: position.contract_size,
        currency: &position.currency,
        bid: price.and_then(|price| price.bid),
        offer: price.and_then(|price| price.offer),
    })
}

fn account_view(stored: Stored) -> LeverageAccount {
    let Stored {
        account,
        balance,
        positions,
    } = stored;
    // A position whose sense is not one of the two is left out of the sums, which then are
    // unknown: Vigie does not read a position it does not understand.
    let holdings: Vec<Option<Holding<'_>>> = positions
        .iter()
        .map(|(position, _, price)| holding(position, price.as_ref()))
        .collect();
    let readable: Option<Vec<Holding<'_>>> = holdings.iter().copied().collect();
    let totals = readable
        .as_deref()
        .map(|all| figures::totals(&account.currency, all));
    let capital = balance
        .as_ref()
        .map(|balance| figures::capital(balance.balance, balance.profit_loss));
    let exposure = totals.and_then(|totals| totals.exposure);
    let gains_agree = totals
        .and_then(|totals| totals.gain)
        .zip(balance.as_ref())
        .map(|(computed, balance)| figures::gains_agree(computed, balance.profit_loss));
    let rows = positions
        .iter()
        .zip(&holdings)
        .map(|((position, name, price), held)| LeveragePosition {
            deal_id: position.deal_id.clone(),
            name: name.clone().unwrap_or_else(|| position.epic.clone()),
            epic: position.epic.clone(),
            side: position.direction.clone(),
            size: position.size,
            open_level: position.open_level,
            price: held.as_ref().and_then(Holding::closing_level),
            gain: held.as_ref().and_then(Holding::running_gain),
            exposure: held.as_ref().and_then(Holding::exposure),
            currency: position.currency.clone(),
            opened_at: position.opened_at,
            stop_level: position.stop_level,
            limit_level: position.limit_level,
            day_change: price.as_ref().and_then(|price| price.day_change),
            closed: price
                .as_ref()
                .and_then(|price| price.status.as_deref())
                .is_some_and(|status| status != "TRADEABLE"),
        })
        .collect();
    LeverageAccount {
        id: account.id,
        label: account.label,
        kind: account.kind,
        currency: account.currency,
        as_of: balance.as_ref().map(|balance| balance.as_of),
        capital,
        running_gain: balance.as_ref().map(|balance| balance.profit_loss),
        margin: balance.as_ref().map(|balance| balance.deposit),
        available: balance.as_ref().map(|balance| balance.available),
        exposure,
        leverage: exposure
            .zip(capital)
            .and_then(|(exposure, capital)| figures::leverage(exposure, capital)),
        gains_agree,
        positions: rows,
    }
}

/// The accounts of a connection worked out from what was last read.
pub(crate) async fn leverage_at(db: &Db, connection: &str) -> Result<LeverageView, AppError> {
    let connection = connection.to_owned();
    let stored = db
        .call(move |conn| {
            let mut found = Vec::new();
            for account in leverage::accounts_of(conn, &connection)? {
                let balance = leverage::latest_balance(conn, &account.id)?;
                let mut positions = Vec::new();
                for position in leverage::positions_of(conn, &account.id)? {
                    let name = leverage::instrument_of(conn, &position.epic)?
                        .map(|instrument| instrument.name);
                    let price = leverage::price_of(conn, &position.epic)?;
                    positions.push((position, name, price));
                }
                found.push(Stored {
                    account,
                    balance,
                    positions,
                });
            }
            Ok(found)
        })
        .await?;
    Ok(LeverageView {
        accounts: stored.into_iter().map(account_view).collect(),
    })
}

#[tauri::command]
pub async fn leverage_view(
    state: State<'_, AppState>,
    connection: String,
) -> Result<LeverageView, AppError> {
    leverage_at(&state.db, &connection).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::leverage::{LevInstrument, LevPosition};

    const EPIC_A: &str = "XX.D.FICTIF.A.IP";
    const EPIC_B: &str = "XX.D.FICTIF.B.CASH";

    fn account(id: &str, currency: &str) -> LevAccount {
        LevAccount {
            id: format!("ig:{id}"),
            connection_id: "ig".into(),
            external_id: id.into(),
            kind: "SPREADBET".into(),
            label: format!("Compte {id}"),
            currency: currency.into(),
        }
    }

    fn position(
        account: &str,
        deal: &str,
        epic: &str,
        side: &str,
        size: f64,
        level: f64,
        currency: &str,
    ) -> LevPosition {
        LevPosition {
            account_id: format!("ig:{account}"),
            deal_id: deal.into(),
            epic: epic.into(),
            direction: side.into(),
            size,
            open_level: level,
            currency: currency.into(),
            contract_size: 1.0,
            opened_at: Some(900),
            stop_level: None,
            limit_level: None,
        }
    }

    async fn base() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            for (epic, name) in [(EPIC_A, "Marché fictif A"), (EPIC_B, "Marché fictif B")] {
                leverage::upsert_instrument(
                    conn,
                    &LevInstrument {
                        epic: epic.into(),
                        name: name.into(),
                        kind: None,
                        currency: None,
                    },
                    1,
                )?;
            }
            for (epic, bid, offer) in [(EPIC_A, 7600.0, 7601.0), (EPIC_B, 49.1, 49.2)] {
                leverage::upsert_price(
                    conn,
                    &LevPrice {
                        epic: epic.into(),
                        bid: Some(bid),
                        offer: Some(offer),
                        status: None,
                        as_of: 1,
                        day_change: None,
                    },
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
        db
    }

    async fn store(
        db: &Db,
        account: LevAccount,
        balance: Option<(f64, f64, f64, f64)>,
        positions: Vec<LevPosition>,
    ) {
        db.call(move |conn| {
            leverage::upsert_account(conn, &account)?;
            if let Some((funds, margin, gain, available)) = balance {
                leverage::add_balance(
                    conn,
                    &LevBalance {
                        account_id: account.id.clone(),
                        as_of: 500,
                        balance: funds,
                        deposit: margin,
                        profit_loss: gain,
                        available,
                    },
                )?;
            }
            leverage::replace_positions(conn, &account.id, &positions)
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_account_shows_its_capital_its_exposure_and_its_leverage_apart() {
        let db = base().await;
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((10_000.0, 1_250.5, 208.0, 8_541.5)),
            vec![
                position("AAAAA", "D1", EPIC_A, "BUY", 2.0, 7500.0, "EUR"),
                position("AAAAA", "D2", EPIC_B, "SELL", 10.0, 50.0, "EUR"),
            ],
        )
        .await;
        let view = leverage_at(&db, "ig").await.unwrap();
        assert_eq!(view.accounts.len(), 1);
        let one = &view.accounts[0];
        assert_eq!(one.capital, Some(10_208.0));
        assert_eq!(one.running_gain, Some(208.0));
        assert_eq!((one.margin, one.available), (Some(1_250.5), Some(8_541.5)));
        // 2 × 7600 + 10 × 49.2: what the positions are worth, not money of the person.
        let exposure = one.exposure.unwrap();
        assert!((exposure - 15_692.0).abs() < 1e-9, "{exposure}");
        let ratio = one.leverage.unwrap();
        assert!((ratio - 15_692.0 / 10_208.0).abs() < 1e-9);
        // The exposure is not a part of the capital.
        assert_ne!(one.capital, one.exposure);
        assert_eq!(one.gains_agree, Some(true));
        assert_eq!(one.as_of, Some(500));
        let [bought, sold] = &one.positions[..] else {
            panic!("{:?}", one.positions)
        };
        assert_eq!(
            (bought.name.as_str(), bought.side.as_str()),
            ("Marché fictif A", "BUY")
        );
        assert_eq!((bought.price, bought.gain), (Some(7600.0), Some(200.0)));
        assert_eq!(sold.price, Some(49.2));
        assert!((sold.gain.unwrap() - 8.0).abs() < 1e-9);
    }

    #[tokio::test]
    async fn an_account_not_read_yet_has_nothing_to_show_but_its_name() {
        let db = base().await;
        store(&db, account("AAAAA", "EUR"), None, vec![]).await;
        let view = leverage_at(&db, "ig").await.unwrap();
        let one = &view.accounts[0];
        assert_eq!(
            (one.capital, one.running_gain, one.margin, one.as_of),
            (None, None, None, None)
        );
        assert_eq!((one.exposure.is_some(), one.leverage), (true, None));
        assert!(one.positions.is_empty());
    }

    #[tokio::test]
    async fn without_a_position_the_exposure_is_zero_and_so_is_the_leverage() {
        let db = base().await;
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((2_500.0, 0.0, 0.0, 2_500.0)),
            vec![],
        )
        .await;
        let one = &leverage_at(&db, "ig").await.unwrap().accounts[0];
        assert_eq!((one.exposure, one.leverage), (Some(0.0), Some(0.0)));
        assert_eq!(one.capital, Some(2_500.0));
    }

    #[tokio::test]
    async fn positions_that_cannot_be_added_leave_the_sums_unknown_not_wrong() {
        let db = base().await;
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((10_000.0, 100.0, 0.0, 9_900.0)),
            vec![
                position("AAAAA", "D1", EPIC_A, "BUY", 2.0, 7500.0, "EUR"),
                position("AAAAA", "D2", EPIC_B, "SELL", 10.0, 50.0, "USD"),
            ],
        )
        .await;
        let one = &leverage_at(&db, "ig").await.unwrap().accounts[0];
        // The capital is the broker's, so it stands; what needs a conversion does not.
        assert_eq!(one.capital, Some(10_000.0));
        assert_eq!(
            (one.exposure, one.leverage, one.gains_agree),
            (None, None, None)
        );
        // Each position still says its own gain, in its own currency.
        assert_eq!(one.positions[0].gain, Some(200.0));
        assert_eq!(one.positions[1].currency, "USD");
    }

    #[tokio::test]
    async fn a_market_without_a_price_has_no_gain_and_leaves_the_sums_unknown() {
        let db = base().await;
        db.call(|conn| {
            leverage::upsert_instrument(
                conn,
                &LevInstrument {
                    epic: "XX.D.SANSCOURS.IP".into(),
                    name: "Marché sans cours".into(),
                    kind: None,
                    currency: None,
                },
                1,
            )
        })
        .await
        .unwrap();
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((10_000.0, 100.0, 0.0, 9_900.0)),
            vec![
                position("AAAAA", "D1", "XX.D.SANSCOURS.IP", "BUY", 1.0, 100.0, "EUR"),
                position("AAAAA", "D2", EPIC_A, "BUY", 2.0, 7500.0, "EUR"),
            ],
        )
        .await;
        let one = &leverage_at(&db, "ig").await.unwrap().accounts[0];
        let line = &one.positions[0];
        assert_eq!(line.name, "Marché sans cours");
        assert_eq!((line.price, line.gain), (None, None));
        // The other one is priced and says its gain; the sums wait for the missing price.
        assert_eq!(one.positions[1].gain, Some(200.0));
        assert_eq!(
            (one.exposure, one.gains_agree, one.leverage),
            (None, None, None)
        );
        assert_eq!(one.capital, Some(10_000.0));
    }

    #[tokio::test]
    async fn a_capital_eaten_away_has_no_leverage() {
        let db = base().await;
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((100.0, 100.0, -150.0, 0.0)),
            vec![position("AAAAA", "D1", EPIC_A, "BUY", 2.0, 7500.0, "EUR")],
        )
        .await;
        let one = &leverage_at(&db, "ig").await.unwrap().accounts[0];
        assert_eq!(one.capital, Some(-50.0));
        assert!(one.exposure.is_some());
        assert_eq!(one.leverage, None);
    }

    #[tokio::test]
    async fn each_connection_shows_its_own_accounts_only() {
        let db = base().await;
        store(
            &db,
            account("AAAAA", "EUR"),
            Some((1.0, 0.0, 0.0, 1.0)),
            vec![],
        )
        .await;
        let mut other = account("ZZZ", "EUR");
        other.connection_id = "autre".into();
        other.id = "autre:ZZZ".into();
        store(&db, other, Some((2.0, 0.0, 0.0, 2.0)), vec![]).await;
        let mine = leverage_at(&db, "ig").await.unwrap();
        assert_eq!(mine.accounts.len(), 1);
        assert_eq!(mine.accounts[0].id, "ig:AAAAA");
        assert!(leverage_at(&db, "tr").await.unwrap().accounts.is_empty());
    }

    #[test]
    fn the_screen_reads_the_names_it_expects() {
        let line = serde_json::to_value(LeveragePosition {
            exposure: None,
            deal_id: "D1".into(),
            name: "M".into(),
            epic: "E".into(),
            side: "BUY".into(),
            size: 1.0,
            open_level: 2.0,
            price: None,
            gain: None,
            currency: "EUR".into(),
            opened_at: None,
            stop_level: Some(3.0),
            limit_level: None,
            day_change: None,
            closed: false,
        })
        .unwrap();
        assert_eq!(line["dealId"], "D1");
        assert_eq!(line["openLevel"], 2.0);
        assert_eq!(line["stopLevel"], 3.0);
        assert!(line.get("limitLevel").is_none() && line.get("closed").is_none());
        assert!(line.get("price").is_none() && line.get("gain").is_none());
    }
}
