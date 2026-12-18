//! What every connector gives back, whatever the broker (PLAN-7 § 2). Amounts are in euros
//! unless a field says otherwise.

use crate::domain::classify::{Flow, Kind};

use super::Family;

/// The type of an account, as the calculations know it (`accounts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    Pea,
    Cto,
    Crypto,
}

impl AccountKind {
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

/// An instrument, as far as the broker tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct InstrumentRef {
    /// Known for most instruments; `None` for a crypto-currency named by its symbol.
    pub isin: Option<String>,
    /// The code the broker uses (`instrument_aliases.code`).
    pub code: String,
    pub name: String,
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
