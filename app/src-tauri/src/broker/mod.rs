//! The brokers Vigie reads (PLAN-7 § 2).
//!
//! Vigie only reads. A broker is a variant of `Connector` (D2): adding one means a variant, a
//! file `broker/<broker>.rs` and a line of the catalogue; the compiler then points at every
//! `match` to complete. The rest of Vigie reads what a connector *can do* (`Capabilities`),
//! never its name.
//!
//! The functions of the contract write nothing to the database: the synchronisation does, in
//! one transaction per connection.

pub mod catalogue;
#[cfg(test)]
pub mod fictif;
pub mod ig;
pub mod model;
pub mod trade_republic;

use chrono::NaiveDate;
use serde::Serialize;

use crate::error::AppError;
use crate::tr::auth::TrSession;
use crate::tr::ws::Channel;
use model::{AccountsRead, Holdings, KnownAccount, OperationsRead};

/// How Vigie reaches the data of a broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AccessKind {
    /// An interface the broker documents and offers.
    OfficialApi,
    /// The interface of its own application, which it does not document.
    Unofficial,
    /// A statement the user gives.
    FileImport,
    /// Figures typed by the user.
    Manual,
}

/// What an account is for the calculations (PLAN-7 D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Family {
    /// Cash accounts: what is bought is paid for and owned.
    Cash,
    /// Leveraged accounts: the exposure is larger than the capital.
    Leveraged,
    /// Contracts of life insurance, known by dated statements (PLAN-14).
    Insurance,
    /// Bank accounts (PLAN-19): never added to the investments.
    Bank,
}

impl Family {
    /// Value of the `accounts.family` column; the contracts of insurance and the
    /// bank accounts are kept elsewhere.
    pub fn as_str(self) -> &'static str {
        match self {
            Family::Cash => "CASH",
            Family::Leveraged => "LEVERAGED",
            Family::Insurance => "INSURANCE",
            Family::Bank => "BANK",
        }
    }
}

/// What a connector can do. The screens and the calculations read these, not the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub access: AccessKind,
    pub families: &'static [Family],
    /// Prices in real time for the instruments it holds.
    pub live_prices: bool,
    /// A tax statement Vigie can read.
    pub tax_document: bool,
    /// A watch list that Vigie shows.
    pub watchlist: bool,
}

/// A broker Vigie can read. One variant per broker of the catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connector {
    TradeRepublic,
    /// A leveraged broker: read by `sync::leverage`, not through `Access`.
    Ig,
    /// Read from a file the user gives (`xtb`), not through `Access`.
    Xtb,
    /// Statements of life insurance, read from a file the user gives (`linxea`).
    Linxea,
    /// Bank accounts, read by `bourso`, not through `Access`.
    BoursoBank,
    /// A broker that exists only in the tests: the proof that a connector is added here and in
    /// `broker/`, and nowhere else.
    #[cfg(test)]
    Fictif,
}

impl Connector {
    /// The connector of a catalogue code; `None` for a code the catalogue does not know.
    pub fn of_broker(code: &str) -> Option<Self> {
        match code {
            catalogue::TRADE_REPUBLIC => Some(Connector::TradeRepublic),
            catalogue::IG => Some(Connector::Ig),
            catalogue::XTB => Some(Connector::Xtb),
            catalogue::LINXEA => Some(Connector::Linxea),
            catalogue::BOURSOBANK => Some(Connector::BoursoBank),
            #[cfg(test)]
            fictif::FICTIF => Some(Connector::Fictif),
            _ => None,
        }
    }

    /// The code of its line in the catalogue.
    pub fn broker(self) -> &'static str {
        match self {
            Connector::TradeRepublic => catalogue::TRADE_REPUBLIC,
            Connector::Ig => catalogue::IG,
            Connector::Xtb => catalogue::XTB,
            Connector::Linxea => catalogue::LINXEA,
            Connector::BoursoBank => catalogue::BOURSOBANK,
            #[cfg(test)]
            Connector::Fictif => fictif::FICTIF,
        }
    }

    pub fn capabilities(self) -> Capabilities {
        match self {
            Connector::TradeRepublic => catalogue::TRADE_REPUBLIC_CAPABILITIES,
            Connector::Ig => catalogue::IG_CAPABILITIES,
            Connector::Xtb => catalogue::XTB_CAPABILITIES,
            Connector::Linxea => catalogue::LINXEA_CAPABILITIES,
            Connector::BoursoBank => catalogue::BOURSOBANK_CAPABILITIES,
            #[cfg(test)]
            Connector::Fictif => fictif::CAPABILITIES,
        }
    }
}

/// A connector with its links open: what the synchronisation of one connection holds while the
/// account is connected. It is the only place that chooses what to call from the variant; the
/// rest of Vigie asks the contract below and never names a broker (PLAN-7 D2).
#[derive(Clone, Copy)]
pub enum Access<'a> {
    TradeRepublic(trade_republic::TradeRepublic<'a>),
    #[cfg(test)]
    Fictif(fictif::Fictif),
}

/// What the application keeps open for the connection while its account is connected, and
/// that a connector may use. A connector that needs nothing of it ignores it.
#[derive(Clone, Copy)]
pub struct Links<'a> {
    pub channel: &'a Channel,
    pub session: &'a TrSession,
}

impl Connector {
    /// The connector with its links open. The only `match` of the synchronisation of the cash
    /// accounts on a broker. `None` for a leveraged connector: it is read by `sync::leverage`,
    /// which writes the tables of version 10 (PLAN-9). `None` too for a broker read from a file:
    /// there is nothing to open.
    pub fn open<'a>(self, links: Links<'a>) -> Option<Access<'a>> {
        match self {
            Connector::TradeRepublic => {
                Some(Access::TradeRepublic(trade_republic::TradeRepublic {
                    channel: links.channel,
                    session: links.session,
                }))
            }
            Connector::Ig | Connector::Xtb | Connector::Linxea | Connector::BoursoBank => None,
            #[cfg(test)]
            Connector::Fictif => Some(Access::Fictif(fictif::Fictif)),
        }
    }

    /// Whether the connector is read through the tables of the leveraged accounts.
    pub fn is_leveraged(self) -> bool {
        self.capabilities().families.contains(&Family::Leveraged)
    }
}

impl Access<'_> {
    pub fn connector(&self) -> Connector {
        match self {
            Access::TradeRepublic(_) => Connector::TradeRepublic,
            #[cfg(test)]
            Access::Fictif(_) => Connector::Fictif,
        }
    }

    /// The accounts of the connection, as the broker names them.
    pub async fn accounts(&self) -> Result<AccountsRead, AppError> {
        match self {
            Access::TradeRepublic(link) => link.accounts().await,
            #[cfg(test)]
            Access::Fictif(broker) => broker.accounts().await,
        }
    }

    /// What the broker says one account holds.
    pub async fn positions(&self, account: &KnownAccount) -> Result<Holdings, AppError> {
        match self {
            Access::TradeRepublic(link) => link.positions(account).await,
            #[cfg(test)]
            Access::Fictif(broker) => broker.positions(account).await,
        }
    }

    /// The operations between two days.
    pub async fn operations(
        &self,
        accounts: &[KnownAccount],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<OperationsRead, AppError> {
        match self {
            Access::TradeRepublic(link) => link.operations(accounts, from, to).await,
            #[cfg(test)]
            Access::Fictif(broker) => broker.operations(accounts, from, to).await,
        }
    }
}

/// The identifier of an account in `accounts.id`. The accounts of the connection that has existed
/// since the first version keep the identifier the broker gave them (PLAN-7 D5); those of any
/// other connection are prefixed by it, so that two brokers can never share one.
pub fn account_id(connection: &str, external_id: &str) -> String {
    if connection == catalogue::TRADE_REPUBLIC_CONNECTION {
        external_id.to_owned()
    } else {
        format!("{connection}:{external_id}")
    }
}

/// The key of a secret of a connection: `<connection>.<name>` (PLAN-7 D3). Whatever a
/// connector keeps in the credential store goes under its own connection.
pub fn secret_key(connection: &str, name: &str) -> String {
    format!("{connection}.{name}")
}

/// The connection (or the service) a key of the credential store belongs to, when it follows
/// the rule: a lower case identifier, a dot, then a name.
pub fn secret_owner(key: &str) -> Option<&str> {
    let (owner, name) = key.split_once('.')?;
    let identifier = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    (identifier(owner) && !name.is_empty()).then_some(owner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accounts_of_the_first_connection_keep_their_identifier() {
        assert_eq!(account_id("tr", "ACC1"), "ACC1");
        assert_eq!(account_id("tr", "CRYPTO"), "CRYPTO");
        assert_eq!(account_id("fic", "ACC1"), "fic:ACC1");
        // The same number at two brokers is two accounts.
        assert_ne!(account_id("fic", "ACC1"), account_id("tr", "ACC1"));
    }

    #[test]
    fn a_secret_key_names_its_connection() {
        assert_eq!(secret_key("tr", "phone"), "tr.phone");
        assert_eq!(secret_owner("tr.cookies.12"), Some("tr"));
        assert_eq!(secret_owner("anthropic.api_key"), Some("anthropic"));
        for refused in ["phone", ".phone", "tr.", "TR.phone", "t r.phone", ""] {
            assert_eq!(secret_owner(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn the_keys_kept_since_the_first_version_follow_the_rule() {
        use crate::secrets::{cookie_entry, API_KEY, COOKIE_COUNT, PHONE, PIN};
        for key in [PHONE, PIN, COOKIE_COUNT] {
            assert_eq!(
                secret_owner(key),
                Some(catalogue::TRADE_REPUBLIC_CONNECTION)
            );
        }
        assert_eq!(
            secret_owner(&cookie_entry(0)),
            Some(catalogue::TRADE_REPUBLIC_CONNECTION)
        );
        assert_eq!(
            secret_owner(&cookie_entry(41)),
            Some(catalogue::TRADE_REPUBLIC_CONNECTION)
        );
        // Not a broker: the key of the service of Claude.
        assert_eq!(secret_owner(API_KEY), Some("anthropic"));
        // And the names are those the rule writes.
        assert_eq!(PHONE, secret_key("tr", "phone"));
        assert_eq!(PIN, secret_key("tr", "pin"));
    }

    #[test]
    fn a_connector_is_found_by_its_code() {
        for entry in catalogue::CATALOGUE {
            let connector = Connector::of_broker(entry.code).expect(entry.code);
            assert_eq!(connector.broker(), entry.code);
            assert_eq!(connector.capabilities().access, entry.access);
            assert_eq!(connector.capabilities().families, entry.families);
        }
        assert_eq!(Connector::of_broker("INCONNU"), None);
    }
}
