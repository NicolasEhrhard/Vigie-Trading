//! What an operation is for the calculations, whatever the broker calls it. The types of a
//! broker are translated by its connector (`broker/`).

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

    /// The flow written in the `transactions.flow` column; `None` for a value this version does
    /// not know.
    pub fn of(text: &str) -> Option<Self> {
        Flow::ALL.into_iter().find(|flow| flow.as_str() == text)
    }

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
