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

/// What an operation is for Vigie, whatever the broker calls it: the value of the
/// `transactions.flow` column (PLAN-7 D6). `Kind` says what is traded; `Flow` says what the
/// rest of the operations are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// A purchase, a sale or a dividend: already told by `Kind`.
    None,
    /// Cash that arrives on the PEA, and counts in its payments.
    PeaDeposit,
    /// Cash that arrives from a bank.
    Deposit,
    /// Cash that leaves.
    Withdrawal,
    /// Interest on the cash.
    Interest,
    /// Shares received without a payment (transfer or contribution).
    SharesIn,
    /// A payment by card.
    Card,
    /// A gift or a referral.
    Bonus,
    /// A type never seen.
    Other,
}

impl Flow {
    pub const ALL: [Flow; 9] = [
        Flow::None,
        Flow::PeaDeposit,
        Flow::Deposit,
        Flow::Withdrawal,
        Flow::Interest,
        Flow::SharesIn,
        Flow::Card,
        Flow::Bonus,
        Flow::Other,
    ];

    /// Value of the `transactions.flow` column.
    pub fn as_str(self) -> &'static str {
        match self {
            Flow::None => "NONE",
            Flow::PeaDeposit => "PEA_DEPOSIT",
            Flow::Deposit => "DEPOSIT",
            Flow::Withdrawal => "WITHDRAWAL",
            Flow::Interest => "INTEREST",
            Flow::SharesIn => "SHARES_IN",
            Flow::Card => "CARD",
            Flow::Bonus => "BONUS",
            Flow::Other => "OTHER",
        }
    }
}

/// The `flow` of a Trade Republic type. Two types that the calculations treat differently
/// never share a value: `TRANSFER_IN` counts in the payments of the PEA, `TRANSFER_INBOUND`
/// does not. Must agree with the `UPDATE` of `db/migrate_v9.sql`.
pub fn flow_of(tr_type: &str) -> Flow {
    match tr_type {
        "BUY" | "SELL" | "DIVIDEND" => Flow::None,
        FREE_RECEIPT => Flow::SharesIn,
        "TRANSFER_IN" => Flow::PeaDeposit,
        "TRANSFER_INBOUND" | "TRANSFER_INSTANT_INBOUND" => Flow::Deposit,
        "TRANSFER_OUT" => Flow::Withdrawal,
        "INTEREST_PAYMENT" => Flow::Interest,
        "CARD_TRANSACTION" => Flow::Card,
        "GIFT" | "REFERRAL" => Flow::Bonus,
        _ => Flow::Other,
    }
}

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
