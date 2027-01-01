//! The catalogue of brokers: one record each (PLAN-7 § 2). Adding a broker adds a line here.

use super::{AccessKind, Capabilities, Family};

pub const TRADE_REPUBLIC: &str = "TRADE_REPUBLIC";
/// The identifier of the connection that has existed since the first version; the one of its
/// secrets (`tr.phone`, `tr.pin`, `tr.cookies.*`).
pub const TRADE_REPUBLIC_CONNECTION: &str = "tr";

pub const TRADE_REPUBLIC_CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::Unofficial,
    families: &[Family::Cash],
    live_prices: true,
    tax_document: false,
    watchlist: true,
};

pub const IG: &str = "IG";
/// The identifier of the connection of IG, and the one of its secrets (`ig.apikey`…).
pub const IG_CONNECTION: &str = "ig";

/// IG: an official API, a leveraged account, prices read once a minute (not in real time).
pub const IG_CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::OfficialApi,
    families: &[Family::Leveraged],
    live_prices: false,
    tax_document: false,
    watchlist: false,
};

pub const XTB: &str = "XTB";
/// The identifier of the connection of XTB.
pub const XTB_CONNECTION: &str = "xtb";

/// XTB: no interface open to its clients, so the file they export (PLAN-11). Its watch list is
/// kept by Vigie.
pub const XTB_CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::FileImport,
    families: &[Family::Cash],
    live_prices: false,
    tax_document: false,
    watchlist: true,
};

pub const LINXEA: &str = "LINXEA";
/// The identifier of the connection of Linxea.
pub const LINXEA_CONNECTION: &str = "linxea";

/// Linxea: the statement of situation its clients download (PLAN-15).
pub const LINXEA_CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::FileImport,
    families: &[Family::Insurance],
    live_prices: false,
    tax_document: false,
    watchlist: false,
};

pub const BOURSOBANK: &str = "BOURSOBANK";
/// The identifier of the connection of BoursoBank, and the one of its secrets.
pub const BOURSOBANK_CONNECTION: &str = "bourso";

/// BoursoBank: its site, with the session the person opens (PLAN-19). Only the bank accounts.
pub const BOURSOBANK_CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::Unofficial,
    families: &[Family::Bank],
    live_prices: false,
    tax_document: false,
    watchlist: false,
};

/// A broker Vigie knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What `connections.broker` holds. Never changes.
    pub code: &'static str,
    pub name: &'static str,
    /// ISO 3166 code of the country of the broker.
    pub country: &'static str,
    pub access: AccessKind,
    pub families: &'static [Family],
    /// The source its failures are written under in `app_errors`.
    pub error_source: &'static str,
    /// The colour of its accounts on the screens.
    pub colour: &'static str,
    /// For a leveraged broker: the percent of the margin the capital falls to when it starts
    /// closing the positions, as it writes it itself (PLAN-17 D11). `None` when it says none.
    pub close_out: Option<u32>,
}

pub const CATALOGUE: &[Entry] = &[
    Entry {
        code: TRADE_REPUBLIC,
        name: "Trade Republic",
        country: "DE",
        access: TRADE_REPUBLIC_CAPABILITIES.access,
        families: TRADE_REPUBLIC_CAPABILITIES.families,
        error_source: "TRADE_REPUBLIC",
        colour: "#c3cad5",
        close_out: None,
    },
    Entry {
        code: IG,
        name: "IG",
        country: "GB",
        access: IG_CAPABILITIES.access,
        families: IG_CAPABILITIES.families,
        error_source: crate::ig::SOURCE,
        colour: "#e4572e",
        // https://www.ig.com/fr/gestion-risques: it starts there, without a guarantee.
        close_out: Some(50),
    },
    Entry {
        code: XTB,
        name: "XTB",
        country: "PL",
        access: XTB_CAPABILITIES.access,
        families: XTB_CAPABILITIES.families,
        error_source: crate::xtb::SOURCE,
        colour: "#a3122b",
        close_out: None,
    },
    Entry {
        code: LINXEA,
        name: "Linxea",
        country: "FR",
        access: LINXEA_CAPABILITIES.access,
        families: LINXEA_CAPABILITIES.families,
        error_source: LINXEA,
        colour: "#1f8a80",
        close_out: None,
    },
    Entry {
        code: BOURSOBANK,
        name: "BoursoBank",
        country: "FR",
        access: BOURSOBANK_CAPABILITIES.access,
        families: BOURSOBANK_CAPABILITIES.families,
        error_source: crate::bourso::SOURCE,
        colour: "#d6007f",
        close_out: None,
    },
    #[cfg(test)]
    super::fictif::ENTRY,
];

/// The sources of failures that are not a broker: the data providers and the application.
const OTHER_ERROR_SOURCES: [&str; 9] = [
    "YAHOO",
    "BINANCE",
    "OPENFIGI",
    "APP",
    "ANTHROPIC",
    "GOOGLE_NEWS",
    "TREASURY",
    "ECB",
    "TRADINGVIEW",
];

pub fn find(code: &str) -> Option<&'static Entry> {
    CATALOGUE.iter().find(|entry| entry.code == code)
}

/// Whether `source` is the one a broker of the catalogue writes its failures under.
pub fn is_broker_source(source: &str) -> bool {
    CATALOGUE.iter().any(|entry| entry.error_source == source)
}

/// Whether `source` may be written in `app_errors`: the sources of the brokers of the
/// catalogue, and the others. `app_errors` has no list of its own (PLAN-7 D4).
pub fn error_source_known(source: &str) -> bool {
    OTHER_ERROR_SOURCES.contains(&source)
        || CATALOGUE.iter().any(|entry| entry.error_source == source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{BINANCE, GOOGLE_NEWS, OPENFIGI, TRADINGVIEW, YAHOO};

    #[test]
    fn each_broker_code_is_unique_and_written_in_capitals() {
        let mut seen = std::collections::BTreeSet::new();
        for entry in CATALOGUE {
            assert!(seen.insert(entry.code), "{} is twice there", entry.code);
            assert!(
                entry
                    .code
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'),
                "{}",
                entry.code
            );
            assert!(!entry.name.is_empty() && entry.country.len() == 2);
            assert!(!entry.families.is_empty());
            assert!(entry.colour.starts_with('#') && entry.colour.len() == 7);
        }
        assert_eq!(
            find(TRADE_REPUBLIC).map(|entry| entry.name),
            Some("Trade Republic")
        );
        assert_eq!(find("INCONNU"), None);
    }

    #[test]
    fn every_source_of_error_is_known() {
        // What the brokers write under, and what the other parts of Vigie write under.
        for entry in CATALOGUE {
            assert!(error_source_known(entry.error_source), "{}", entry.code);
        }
        for source in [
            YAHOO,
            BINANCE,
            OPENFIGI,
            GOOGLE_NEWS,
            TRADINGVIEW,
            "APP",
            "ANTHROPIC",
            "TREASURY",
            "ECB",
        ] {
            assert!(error_source_known(source), "{source}");
        }
        assert!(!error_source_known("INCONNU"));
        assert!(!error_source_known(""));
        // The sources of the first versions are all still allowed.
        for source in ["TRADE_REPUBLIC", "YAHOO", "BINANCE", "OPENFIGI", "APP"] {
            assert!(error_source_known(source));
        }
    }
}
