//! Operation types, as validated in `docs/tr-correspondances.md`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Buy,
    Sell,
    Dividend,
    Ignore,
}

impl Kind {
    /// Value of the `transactions.kind` column.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Buy => "BUY",
            Kind::Sell => "SELL",
            Kind::Dividend => "DIVIDEND",
            Kind::Ignore => "IGNORE",
        }
    }
}

/// Shares brought in without a payment (transfer or contribution). The file gives no
/// amount: they count as bought at the close of the day they arrived.
pub const FREE_RECEIPT: &str = "FREE_RECEIPT";

/// `None` for a type never seen: it counts as `Ignore` and must be reported.
pub fn classify(tr_type: &str) -> Option<Kind> {
    match tr_type {
        "BUY" | FREE_RECEIPT => Some(Kind::Buy),
        "SELL" => Some(Kind::Sell),
        "DIVIDEND" => Some(Kind::Dividend),
        "INTEREST_PAYMENT"
        | "CARD_TRANSACTION"
        | "GIFT"
        | "REFERRAL"
        | "TRANSFER_IN"
        | "TRANSFER_OUT"
        | "TRANSFER_INBOUND"
        | "TRANSFER_INSTANT_INBOUND" => Some(Kind::Ignore),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_validated_table() {
        assert_eq!(classify("BUY"), Some(Kind::Buy));
        assert_eq!(classify("FREE_RECEIPT"), Some(Kind::Buy));
        assert_eq!(classify("SELL"), Some(Kind::Sell));
        assert_eq!(classify("DIVIDEND"), Some(Kind::Dividend));
        assert_eq!(classify("CARD_TRANSACTION"), Some(Kind::Ignore));
        assert_eq!(classify("SOMETHING_NEW"), None);
    }
}
