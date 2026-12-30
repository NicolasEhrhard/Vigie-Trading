//! What IG answers, as `docs/ig.md` describes it. Unknown fields are ignored, and a field IG may
//! leave out is optional: an answer that changes shape is reported by the caller, never guessed.
//!
//! The figures of the transactions arrive as **text** (`"E1,000.00"`, `"+5"`): `amount_of` and
//! `size_of` read them.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppError;

/// Reads an answer. The caller records the failure under the name of its request.
pub fn read<T: DeserializeOwned>(value: Value) -> Result<T, AppError> {
    serde_json::from_value(value)
        .map_err(|error| AppError::Invalid(format!("Réponse inattendue d'IG : {error}")))
}

/// The body of `POST /session` (version 2). The tokens are in the headers, not here.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBody {
    /// The account the session reads until another is chosen.
    pub current_account_id: String,
    pub account_type: Option<String>,
    pub currency_iso_code: Option<String>,
    pub dealing_enabled: Option<bool>,
}

/// The body of `POST /session` (version 3): the account it opens on, and the tokens of the session.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OauthSessionBody {
    pub account_id: String,
    pub oauth_token: OauthToken,
}

/// The access token, valid for `expires_in` seconds, and the one that renews it.
#[derive(Debug, Deserialize)]
pub struct OauthToken {
    pub access_token: String,
    /// IG writes the number of seconds as text.
    pub expires_in: Option<String>,
}

/// What IG says when it refuses a call.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub error_code: Option<String>,
}

/// `GET /accounts`.
#[derive(Debug, Deserialize)]
pub struct Accounts {
    pub accounts: Vec<Account>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub account_id: String,
    pub account_name: String,
    /// `CFD`, `SPREADBET` or `PHYSICAL` (shares). Only the first two are leveraged.
    pub account_type: String,
    pub status: Option<String>,
    pub preferred: Option<bool>,
    pub balance: Balance,
    /// ISO code (`EUR`).
    pub currency: String,
}

/// The figures of an account. `balance + profit_loss` is its capital (`docs/ig.md`, D6).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub balance: f64,
    /// The margin held by the open positions.
    pub deposit: f64,
    /// The running gain or loss of the open positions.
    pub profit_loss: f64,
    pub available: f64,
}

impl Balance {
    /// What the account is worth if everything were closed now.
    pub fn capital(&self) -> f64 {
        self.balance + self.profit_loss
    }
}

/// `GET /positions` (version 2).
#[derive(Debug, Deserialize)]
pub struct Positions {
    pub positions: Vec<OpenPosition>,
}

#[derive(Debug, Deserialize)]
pub struct OpenPosition {
    pub position: Deal,
    pub market: PositionMarket,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub deal_id: String,
    pub size: f64,
    /// `BUY` or `SELL`.
    pub direction: String,
    /// The level the position was opened at.
    pub level: f64,
    pub currency: String,
    pub contract_size: Option<f64>,
    /// The levels at which IG closes the position by itself, when the person set them.
    pub stop_level: Option<f64>,
    pub limit_level: Option<f64>,
    /// Whether the stop is guaranteed.
    pub controlled_risk: Option<bool>,
    #[serde(rename = "createdDateUTC")]
    pub created_date_utc: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionMarket {
    pub epic: String,
    pub instrument_name: String,
    pub instrument_type: Option<String>,
    /// Price to sell at: the one a bought position closes at.
    pub bid: Option<f64>,
    /// Price to buy at: the one a sold position closes at.
    pub offer: Option<f64>,
    pub market_status: Option<String>,
    /// The move of the day, in percent.
    pub percentage_change: Option<f64>,
}

/// `GET /history/transactions` (version 2).
#[derive(Debug, Deserialize)]
pub struct Transactions {
    pub transactions: Vec<Transaction>,
    pub metadata: Option<TransactionsMetadata>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub date_utc: String,
    pub instrument_name: String,
    /// `DEAL` (a closed position), `DEPO` (a deposit), `WITH` (a withdrawal)… Any other type is
    /// reported, never guessed.
    pub transaction_type: String,
    pub reference: String,
    /// Text: a currency mark, then the amount (`"E125.50"`, `"E-200.00"`).
    pub profit_and_loss: String,
    pub open_level: Option<String>,
    pub close_level: Option<String>,
    /// Text: `"+5"`, `"-3"` or `"-"` when there is none.
    pub size: Option<String>,
    pub cash_transaction: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionsMetadata {
    pub page_data: PageData,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageData {
    pub page_number: u32,
    pub total_pages: u32,
}

/// `GET /markets?epics=…&filter=SNAPSHOT_ONLY` (version 2).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Markets {
    pub market_details: Vec<MarketDetail>,
}

#[derive(Debug, Deserialize)]
pub struct MarketDetail {
    pub instrument: MarketInstrument,
    pub snapshot: Snapshot,
}

#[derive(Debug, Deserialize)]
pub struct MarketInstrument {
    pub epic: String,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub bid: Option<f64>,
    pub offer: Option<f64>,
    pub market_status: Option<String>,
    pub percentage_change: Option<f64>,
    #[serde(rename = "updateTimeUTC")]
    pub update_time_utc: Option<String>,
}

/// `GET /prices/{epic}` (version 3): the candles of a market.
#[derive(Debug, Deserialize)]
pub struct Prices {
    pub prices: Vec<PricePoint>,
    pub metadata: Option<PricesMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PricePoint {
    /// `2026-12-10T08:30:00`.
    #[serde(rename = "snapshotTimeUTC")]
    pub snapshot_time_utc: Option<String>,
    pub open_price: PriceLevel,
    pub close_price: PriceLevel,
    pub high_price: PriceLevel,
    pub low_price: PriceLevel,
    pub last_traded_volume: Option<f64>,
}

/// One price of a candle: what it could be sold and bought at.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceLevel {
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub last_traded: Option<f64>,
}

impl PriceLevel {
    /// The middle of the two prices, else the one there is, else the last traded.
    pub fn middle(&self) -> Option<f64> {
        match (self.bid, self.ask) {
            (Some(bid), Some(ask)) => Some((bid + ask) / 2.0),
            (one, other) => one.or(other).or(self.last_traded),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PricesMetadata {
    pub page_data: Option<PageData>,
    pub allowance: Option<Allowance>,
}

/// What IG grants of the history of prices, in points, and the seconds before it starts again.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Allowance {
    #[serde(default, deserialize_with = "number")]
    pub remaining_allowance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub total_allowance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub allowance_expiry: Option<f64>,
}

/// A figure IG may write as a number or as text; `None` for anything else.
fn number<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Option<f64>, D::Error> {
    let figure: Option<f64> = match Value::deserialize(source)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    Ok(figure.filter(|figure| figure.is_finite()))
}

/// `GET /markets?epics=…&filter=ALL` (version 2): what IG asks for each market.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketRulesPage {
    pub market_details: Vec<MarketRules>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketRules {
    pub instrument: RulesInstrument,
    pub snapshot: Option<Snapshot>,
    pub dealing_rules: Option<DealingRules>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesInstrument {
    pub epic: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub name: Option<String>,
    #[serde(default, deserialize_with = "number")]
    pub contract_size: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub margin_factor: Option<f64>,
    /// `PERCENTAGE` or `POINTS`.
    pub margin_factor_unit: Option<String>,
    /// The rate grows with the size: one band each.
    pub margin_deposit_bands: Option<Vec<MarginBand>>,
    pub currencies: Option<Vec<MarketCurrency>>,
}

#[derive(Debug, Deserialize)]
pub struct MarginBand {
    #[serde(default, deserialize_with = "number")]
    pub min: Option<f64>,
    /// `None` for the last band.
    #[serde(default, deserialize_with = "number")]
    pub max: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub margin: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketCurrency {
    pub code: Option<String>,
    pub is_default: Option<bool>,
    #[serde(default, deserialize_with = "number")]
    pub base_exchange_rate: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub exchange_rate: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DealingRules {
    pub min_deal_size: Option<Rule>,
}

#[derive(Debug, Deserialize)]
pub struct Rule {
    pub unit: Option<String>,
    #[serde(default, deserialize_with = "number")]
    pub value: Option<f64>,
}

/// `GET /markets?searchTerm=…` (version 1).
#[derive(Debug, Deserialize)]
pub struct FoundMarkets {
    pub markets: Vec<FoundMarket>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundMarket {
    pub epic: String,
    pub instrument_name: String,
    pub instrument_type: Option<String>,
    pub expiry: Option<String>,
}

/// The amount of a text such as `"E1,000.00"`, `"E-200.00"`, `"-£12.30"` or `"$7"`: the sign
/// and the digits, whatever the currency mark before them. `None` when there is no figure.
pub fn amount_of(text: &str) -> Option<f64> {
    let negative = text.contains('-');
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let value: f64 = digits.parse().ok()?;
    Some(if negative { -value } else { value })
}

/// The size of a text such as `"+5"` or `"-3"`; `None` for `"-"` or an empty text.
pub fn size_of(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || text == "-" {
        return None;
    }
    text.trim_start_matches('+').parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/ig-samples")
            .join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn accounts_read_and_the_capital_adds_the_running_gain() {
        let accounts: Accounts = read(sample("accounts.json")).unwrap();
        assert_eq!(accounts.accounts.len(), 2);
        let first = &accounts.accounts[0];
        assert_eq!(first.account_type, "SPREADBET");
        assert_eq!(first.currency, "EUR");
        assert!((first.balance.capital() - 10208.0).abs() < 1e-9);
        assert!((accounts.accounts[1].balance.capital() - 2500.0).abs() < 1e-9);
    }

    #[test]
    fn positions_read_both_directions() {
        let positions: Positions = read(sample("positions.json")).unwrap();
        assert_eq!(positions.positions.len(), 2);
        let bought = &positions.positions[0];
        assert_eq!(bought.position.direction, "BUY");
        assert_eq!(bought.market.epic, "XX.D.FICTIF.A.IP");
        assert_eq!(bought.market.bid, Some(7600.0));
        assert_eq!(
            bought.position.created_date_utc.as_deref(),
            Some("2026-12-10T08:30:00")
        );
        let sold = &positions.positions[1];
        assert_eq!(sold.position.direction, "SELL");
        assert_eq!(sold.position.level, 50.0);
        assert_eq!(sold.market.offer, Some(49.2));
    }

    #[test]
    fn transactions_read_with_their_text_figures() {
        let transactions: Transactions = read(sample("transactions.json")).unwrap();
        assert_eq!(transactions.transactions.len(), 3);
        let deal = &transactions.transactions[0];
        assert_eq!(deal.transaction_type, "DEAL");
        assert_eq!(amount_of(&deal.profit_and_loss), Some(125.5));
        assert_eq!(size_of(deal.size.as_deref().unwrap()), Some(5.0));
        let deposit = &transactions.transactions[1];
        assert!(deposit.cash_transaction);
        assert_eq!(amount_of(&deposit.profit_and_loss), Some(1000.0));
        assert_eq!(size_of(deposit.size.as_deref().unwrap()), None);
        let withdrawal = &transactions.transactions[2];
        assert_eq!(amount_of(&withdrawal.profit_and_loss), Some(-200.0));
        assert_eq!(transactions.metadata.unwrap().page_data.total_pages, 1);
    }

    #[test]
    fn markets_read_a_snapshot() {
        let markets: Markets = read(sample("markets.json")).unwrap();
        assert_eq!(markets.market_details.len(), 2);
        assert_eq!(markets.market_details[0].snapshot.offer, Some(7601.0));
        assert_eq!(
            markets.market_details[0]
                .snapshot
                .update_time_utc
                .as_deref(),
            Some("09:15:00")
        );
        assert_eq!(
            markets.market_details[1].snapshot.market_status.as_deref(),
            Some("EDITS_ONLY")
        );
    }

    #[test]
    fn text_figures_read_whatever_the_currency_mark() {
        assert_eq!(amount_of("E1,000.00"), Some(1000.0));
        assert_eq!(amount_of("E-200.00"), Some(-200.0));
        assert_eq!(amount_of("-£12.30"), Some(-12.3));
        assert_eq!(amount_of("$7"), Some(7.0));
        assert_eq!(amount_of("-"), None);
        assert_eq!(amount_of(""), None);
        assert_eq!(size_of("+5"), Some(5.0));
        assert_eq!(size_of("-3"), Some(-3.0));
        assert_eq!(size_of("-"), None);
    }

    #[test]
    fn a_missing_required_field_is_reported() {
        let broken = serde_json::json!({ "accounts": [{ "accountId": "A" }] });
        assert!(read::<Accounts>(broken).is_err());
    }
}
