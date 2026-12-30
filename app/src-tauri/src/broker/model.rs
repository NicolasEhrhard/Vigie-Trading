//! What every connector gives back, whatever the broker (PLAN-7 § 2). Amounts are in euros
//! unless a field says otherwise.

use crate::domain::classify::{Flow, Kind};
use crate::domain::margin::Band;

use super::Family;

/// The type of an account, as the calculations know it (`accounts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    Pea,
    Cto,
    Crypto,
}

impl AccountKind {
    /// The kind written in `accounts.kind`; `None` for a value this version does not know.
    pub fn of(text: &str) -> Option<Self> {
        match text {
            "PEA" => Some(AccountKind::Pea),
            "CTO" => Some(AccountKind::Cto),
            "CRYPTO" => Some(AccountKind::Crypto),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AccountKind::Pea => "PEA",
            AccountKind::Cto => "CTO",
            AccountKind::Crypto => "CRYPTO",
        }
    }
}

/// What an instrument is (`instruments.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    Stock,
    Etf,
    Crypto,
    Other,
}

impl Nature {
    pub fn as_str(self) -> &'static str {
        match self {
            Nature::Stock => "STOCK",
            Nature::Etf => "ETF",
            Nature::Crypto => "CRYPTO",
            Nature::Other => "OTHER",
        }
    }
}

/// An account, as the broker names it.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerAccount {
    /// The identifier at the broker (`accounts.external_id`).
    pub external_id: String,
    pub kind: AccountKind,
    pub family: Family,
    pub currency: String,
    pub label: String,
}

/// An account Vigie already knows: what a connector needs to ask for its positions or to place
/// an operation.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownAccount {
    /// `BrokerAccount::external_id`.
    pub external_id: String,
    pub kind: AccountKind,
}

/// The accounts a connector found.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct AccountsRead {
    pub accounts: Vec<BrokerAccount>,
    /// Account types of the broker this version does not know, to report.
    pub unknown: Vec<String>,
}

/// What the broker says one read of its positions holds.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Holdings {
    /// The accounts this read replaces: some brokers list the positions of several accounts
    /// together (the crypto-currencies of Trade Republic come with the securities account).
    pub covers: Vec<String>,
    pub positions: Vec<BrokerPosition>,
}

/// The operations a connector read, and what it could not make of some lines.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct OperationsRead {
    pub operations: Vec<BrokerOperation>,
    /// Types of operation this version does not know: they are kept, and reported.
    pub unknown_types: std::collections::BTreeSet<String>,
    /// Lines that could not be read, with the reason.
    pub problems: Vec<String>,
}

/// An instrument, as far as the broker tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct InstrumentRef {
    /// Known for most instruments; `None` for a crypto-currency named by its symbol.
    pub isin: Option<String>,
    /// The code the broker uses (`instrument_aliases.code`).
    pub code: String,
    /// Empty when the line does not tell it (an operation).
    pub name: String,
    /// `Other` when the line does not tell it (an operation).
    pub nature: Nature,
}

/// What the broker says an account holds. The quantity is the broker's; Vigie computes its
/// own from the operations and compares.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerPosition {
    /// `BrokerAccount::external_id`.
    pub account: String,
    pub instrument: InstrumentRef,
    pub quantity: f64,
}

/// An operation, translated into the vocabulary of the calculations.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerOperation {
    pub id: String,
    /// `BrokerAccount::external_id`.
    pub account: String,
    /// Unix seconds UTC.
    pub ts: i64,
    pub kind: Kind,
    pub flow: Flow,
    /// The type as the broker writes it, kept for audit.
    pub broker_type: String,
    pub instrument: Option<InstrumentRef>,
    pub quantity: Option<f64>,
    pub price: Option<f64>,
    /// Always positive.
    pub amount: f64,
    pub fee: f64,
    pub tax: f64,
    /// The line as the broker gave it, as JSON.
    pub raw: String,
}

// ---- Leveraged accounts (PLAN-9): what a connector of such a broker gives back. ----

/// The type of a leveraged account (`lev_accounts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevKind {
    Cfd,
    SpreadBet,
}

impl LevKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LevKind::Cfd => "CFD",
            LevKind::SpreadBet => "SPREADBET",
        }
    }
}

/// The sense of a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Buy,
    Sell,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Buy => "BUY",
            Direction::Sell => "SELL",
        }
    }
}

/// The figures of an account, as the broker says them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevFigures {
    pub balance: f64,
    /// The margin held by the open positions.
    pub deposit: f64,
    /// The running gain or loss.
    pub profit_loss: f64,
    pub available: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevBrokerAccount {
    /// The identifier at the broker.
    pub external_id: String,
    pub kind: LevKind,
    pub label: String,
    pub currency: String,
    pub figures: LevFigures,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct LevAccountsRead {
    pub accounts: Vec<LevBrokerAccount>,
    /// Account types this version does not know, to report.
    pub unknown: Vec<String>,
}

/// The price of a market at one read.
#[derive(Debug, Clone, PartialEq)]
pub struct LevQuote {
    pub epic: String,
    pub bid: Option<f64>,
    pub offer: Option<f64>,
    pub status: Option<String>,
    /// The move of the day, in percent, when the broker says it.
    pub day_change: Option<f64>,
}

/// What the broker asks for a market.
#[derive(Debug, Clone, PartialEq)]
pub struct LevRules {
    pub epic: String,
    /// The rates of its margin; empty when the broker does not say them in percent.
    pub bands: Vec<Band>,
    pub min_size: Option<f64>,
    /// What one unit of size is worth for one point, in `currency`.
    pub contract_size: Option<f64>,
    /// The currency the market is dealt in, when the broker says a single one or a usual one.
    pub currency: Option<String>,
}

impl LevRules {
    /// What is kept of them.
    pub fn kept(&self) -> crate::db::margin::Rules {
        crate::db::margin::Rules {
            bands: self.bands.clone(),
            min_size: self.min_size,
            contract_size: self.contract_size,
            currency: self.currency.clone(),
        }
    }
}

/// A market looked for by its name.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevFound {
    pub epic: String,
    pub name: String,
    #[serde(skip)]
    pub kind: Option<String>,
    /// The end of the contract, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiry: Option<String>,
}

/// A market that may not be held: what it is, what it asks and its price.
#[derive(Debug, Clone, PartialEq)]
pub struct LevMarket {
    pub name: String,
    pub kind: Option<String>,
    pub rules: LevRules,
    pub quote: LevQuote,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevBrokerPosition {
    pub deal_id: String,
    /// The code of the market at the broker.
    pub epic: String,
    pub name: String,
    /// The type of market the broker gives (`INDICES`, `SHARES`…).
    pub market_kind: Option<String>,
    pub direction: Direction,
    pub size: f64,
    pub open_level: f64,
    pub currency: String,
    pub contract_size: f64,
    /// Unix seconds UTC.
    pub opened_at: Option<i64>,
    /// The price of its market in the same answer.
    /// Where the broker closes the position by itself, when set.
    pub stop_level: Option<f64>,
    pub limit_level: Option<f64>,
    pub quote: LevQuote,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct LevHoldings {
    pub positions: Vec<LevBrokerPosition>,
    /// Lines that could not be read, with the reason.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevBrokerOperation {
    /// The reference at the broker.
    pub id: String,
    /// Unix seconds UTC.
    pub ts: i64,
    pub flow: Flow,
    /// The type as the broker writes it, kept for audit.
    pub broker_type: String,
    /// The history names the market, not its code.
    pub instrument_name: Option<String>,
    pub size: Option<f64>,
    pub open_level: Option<f64>,
    pub close_level: Option<f64>,
    /// Signed: a gain is positive, a loss negative.
    pub amount: f64,
    /// The line as the broker gave it, as JSON.
    pub raw: String,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct LevOperationsRead {
    pub operations: Vec<LevBrokerOperation>,
    /// Types of operation this version does not know: they are kept as `OTHER`, and reported.
    pub unknown_types: std::collections::BTreeSet<String>,
    /// Lines that could not be read, with the reason.
    pub problems: Vec<String>,
}

#[cfg(test)]
impl InstrumentRef {
    /// An instrument known by its ISIN alone.
    pub fn of_isin(isin: &str) -> Self {
        InstrumentRef {
            isin: Some(isin.to_owned()),
            code: isin.to_owned(),
            name: String::new(),
            nature: Nature::Other,
        }
    }
}

#[cfg(test)]
impl BrokerOperation {
    /// An operation of Trade Republic for the tests, with nothing but what identifies it: the
    /// `flow` is the one of its type, and the amounts are for the test to set.
    pub fn sample(id: &str, account: &str, ts: i64, kind: Kind, broker_type: &str) -> Self {
        BrokerOperation {
            id: id.to_owned(),
            account: account.to_owned(),
            ts,
            kind,
            flow: super::trade_republic::flow_of(broker_type),
            broker_type: broker_type.to_owned(),
            instrument: None,
            quantity: None,
            price: None,
            amount: 0.0,
            fee: 0.0,
            tax: 0.0,
            raw: "{}".to_owned(),
        }
    }

    /// The same operation on an instrument, or on none.
    pub fn on(mut self, isin: Option<&str>) -> Self {
        self.instrument = isin.map(InstrumentRef::of_isin);
        self
    }
}
