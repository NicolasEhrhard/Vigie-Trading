//! The figures of a leveraged account (PLAN-9 D5 and D6): pure functions, no database.
//!
//! An account of this kind is worth its **capital** (its funds plus the gains and losses in
//! progress), never the exposure of its positions. Three things are shown apart and never added:
//! the capital, the exposure (what the positions are worth at the market) and the leverage (the
//! exposure divided by the capital).

/// The sense of a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    /// From the column `lev_positions.direction`; `None` for another word.
    pub fn of(text: &str) -> Option<Self> {
        match text {
            "BUY" => Some(Side::Buy),
            "SELL" => Some(Side::Sell),
            _ => None,
        }
    }
}

/// An open position with the price of its market.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Holding<'a> {
    pub side: Side,
    pub size: f64,
    pub open_level: f64,
    pub contract_size: f64,
    pub currency: &'a str,
    pub bid: Option<f64>,
    pub offer: Option<f64>,
}

impl Holding<'_> {
    /// The price the position would be closed at: a purchase is closed by selling, at the bid;
    /// a sale is closed by buying back, at the offer. `None` while the market has no price.
    pub fn closing_level(&self) -> Option<f64> {
        match self.side {
            Side::Buy => self.bid,
            Side::Sell => self.offer,
        }
        .filter(|level| level.is_finite() && *level > 0.0)
    }

    /// The gain or the loss in progress, in the currency of the position: `(bid − level) × size ×
    /// contract` for a purchase, `(level − offer) × size × contract` for a sale. `None` without a
    /// price: Vigie does not guess one.
    pub fn running_gain(&self) -> Option<f64> {
        let level = self.closing_level()?;
        let moved = match self.side {
            Side::Buy => level - self.open_level,
            Side::Sell => self.open_level - level,
        };
        Some(moved * self.size * self.contract_size)
    }

    /// What the position is worth at the market: size × price × contract. Always positive, a
    /// sale is as exposed as a purchase. `None` without a price.
    pub fn exposure(&self) -> Option<f64> {
        Some(self.closing_level()? * self.size.abs() * self.contract_size)
    }
}

/// What an account is worth: its funds plus the gains and losses in progress. The margin held
/// is not added, it is already a part of the funds.
pub fn capital(balance: f64, profit_loss: f64) -> f64 {
    balance + profit_loss
}

/// The exposure divided by the capital. `None` when the capital is not positive: a ratio over
/// nothing says nothing.
pub fn leverage(exposure: f64, capital: f64) -> Option<f64> {
    (capital > 0.0).then(|| exposure / capital)
}

/// What the positions of one account add up to, when they can be added: all in the currency of
/// the account, and all priced. A position in another currency or without a price makes the sum
/// unknown rather than wrong (Vigie does not convert currencies here).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Totals {
    pub gain: Option<f64>,
    pub exposure: Option<f64>,
}

pub fn totals(account_currency: &str, holdings: &[Holding<'_>]) -> Totals {
    let addable = holdings
        .iter()
        .all(|holding| holding.currency == account_currency);
    let sum = |value: fn(&Holding<'_>) -> Option<f64>| {
        addable
            .then(|| holdings.iter().map(value).sum::<Option<f64>>())
            .flatten()
    };
    Totals {
        gain: sum(|holding| holding.running_gain()),
        exposure: sum(|holding| holding.exposure()),
    }
}

/// The moves against every position that the margin page shows, in percent (PLAN-12 D14).
pub const MOVES: [f64; 3] = [1.0, 2.0, 5.0];

/// What a move against every market at once would cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shock {
    pub percent: f64,
    pub loss: f64,
    /// The capital after the loss, when the capital is known; it can go below zero.
    pub remaining: Option<f64>,
}

/// Each market moving against its position by the same percentage: purchases fall and sales
/// rise, so they never offset each other. A plain product of the exposure: no stop is counted.
pub fn shocks(exposure: f64, capital: Option<f64>) -> [Shock; 3] {
    MOVES.map(|percent| {
        let loss = exposure * percent / 100.0;
        Shock {
            percent,
            loss,
            remaining: capital.map(|capital| capital - loss),
        }
    })
}

/// The part of the capital held as a margin, in percent. `None` over a capital that is not
/// positive.
pub fn margin_share(margin: f64, capital: f64) -> Option<f64> {
    (capital > 0.0).then(|| margin / capital * 100.0)
}

/// Whether the sum of the gains computed by Vigie falls on the one the broker gives for the
/// account (PLAN-9 D6). The two are read a few seconds apart and rounded in their own way, so a
/// small gap is normal: half a unit, plus one percent of the larger figure.
pub fn gains_agree(computed: f64, broker: f64) -> bool {
    (computed - broker).abs() <= 0.5 + 0.01 * computed.abs().max(broker.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(side: Side, size: f64, level: f64, bid: f64, offer: f64) -> Holding<'static> {
        Holding {
            side,
            size,
            open_level: level,
            contract_size: 1.0,
            currency: "EUR",
            bid: Some(bid),
            offer: Some(offer),
        }
    }

    #[test]
    fn a_purchase_gains_when_the_bid_rises_above_its_level() {
        // 2 per point, opened at 7500, the market now sells at 7600: +100 points × 2.
        let long = holding(Side::Buy, 2.0, 7500.0, 7600.0, 7601.0);
        assert_eq!(long.running_gain(), Some(200.0));
        // It is closed by selling, so the offer does not count.
        assert_eq!(long.closing_level(), Some(7600.0));
        let losing = holding(Side::Buy, 2.0, 7500.0, 7450.0, 7451.0);
        assert_eq!(losing.running_gain(), Some(-100.0));
    }

    #[test]
    fn a_sale_gains_when_the_offer_falls_below_its_level() {
        // 10 per point, opened at 50.0, the market now buys back at 49.2: +0.8 × 10.
        let short = holding(Side::Sell, 10.0, 50.0, 49.1, 49.2);
        let gain = short.running_gain().unwrap();
        assert!((gain - 8.0).abs() < 1e-9, "{gain}");
        assert_eq!(short.closing_level(), Some(49.2));
        let losing = holding(Side::Sell, 10.0, 50.0, 51.9, 52.0);
        assert!((losing.running_gain().unwrap() + 20.0).abs() < 1e-9);
    }

    #[test]
    fn the_contract_size_scales_the_gain_and_the_exposure() {
        let mut one = holding(Side::Buy, 3.0, 100.0, 110.0, 111.0);
        one.contract_size = 10.0;
        assert_eq!(one.running_gain(), Some(300.0));
        assert_eq!(one.exposure(), Some(3300.0));
    }

    #[test]
    fn a_position_of_size_zero_has_nothing_and_a_missing_price_is_not_guessed() {
        let none = holding(Side::Buy, 0.0, 7500.0, 7600.0, 7601.0);
        assert_eq!(none.running_gain(), Some(0.0));
        assert_eq!(none.exposure(), Some(0.0));
        let mut unpriced = holding(Side::Buy, 2.0, 7500.0, 7600.0, 7601.0);
        unpriced.bid = None;
        assert_eq!((unpriced.running_gain(), unpriced.exposure()), (None, None));
        // A price of zero is a market with no quote, not a free one.
        unpriced.bid = Some(0.0);
        assert_eq!(unpriced.running_gain(), None);
        // The other side's price does not stand in for the missing one.
        unpriced.bid = None;
        assert!(unpriced.offer.is_some());
        assert_eq!(unpriced.closing_level(), None);
    }

    #[test]
    fn a_sale_is_as_exposed_as_a_purchase() {
        let long = holding(Side::Buy, 2.0, 7500.0, 7600.0, 7601.0);
        let short = holding(Side::Sell, 2.0, 7500.0, 7599.0, 7600.0);
        assert_eq!(long.exposure(), Some(15_200.0));
        assert_eq!(short.exposure(), Some(15_200.0));
    }

    #[test]
    fn the_capital_is_the_funds_and_the_gains_and_never_the_exposure() {
        assert_eq!(capital(10_000.0, -180.25), 9_819.75);
        assert_eq!(capital(10_000.0, 0.0), 10_000.0);
        assert_eq!(capital(0.0, 0.0), 0.0);
    }

    #[test]
    fn the_leverage_is_the_exposure_over_the_capital() {
        assert_eq!(leverage(30_000.0, 10_000.0), Some(3.0));
        assert_eq!(leverage(0.0, 10_000.0), Some(0.0));
        // Nothing to divide by, or a capital eaten away: no ratio.
        assert_eq!(leverage(30_000.0, 0.0), None);
        assert_eq!(leverage(30_000.0, -5.0), None);
    }

    #[test]
    fn the_totals_add_what_can_be_added_and_say_so_when_they_cannot() {
        let both = [
            holding(Side::Buy, 2.0, 7500.0, 7600.0, 7601.0),
            holding(Side::Sell, 10.0, 50.0, 49.1, 49.2),
        ];
        let total = totals("EUR", &both);
        assert!((total.gain.unwrap() - 208.0).abs() < 1e-9);
        assert!((total.exposure.unwrap() - (15_200.0 + 492.0)).abs() < 1e-9);
        // No position: nothing is held, and the sums are zero, not unknown.
        assert_eq!(
            totals("EUR", &[]),
            Totals {
                gain: Some(0.0),
                exposure: Some(0.0)
            }
        );
        // One in another currency: no sum, since Vigie would have to convert it.
        let mut dollars = both;
        dollars[1].currency = "USD";
        assert_eq!(
            totals("EUR", &dollars),
            Totals {
                gain: None,
                exposure: None
            }
        );
        // One without a price: no sum either, the figure would be wrong.
        let mut unpriced = both;
        unpriced[0].bid = None;
        assert_eq!(totals("EUR", &unpriced).gain, None);
    }

    #[test]
    fn the_control_tolerates_rounding_and_the_seconds_between_two_reads_but_not_a_wrong_formula() {
        assert!(gains_agree(-180.25, -180.25));
        assert!(gains_agree(-180.25, -180.0));
        assert!(gains_agree(208.0, 209.5));
        // A formula that is wrong by a factor (a contract size forgotten) shows.
        assert!(!gains_agree(2_080.0, 208.0));
        assert!(!gains_agree(208.0, -208.0));
        assert!(!gains_agree(0.0, 5.0));
    }

    #[test]
    fn a_move_against_every_market_costs_that_share_of_the_exposure() {
        let [one, two, five] = shocks(30_000.0, Some(1_000.0));
        assert_eq!((one.loss, one.remaining), (300.0, Some(700.0)));
        assert_eq!((two.loss, two.remaining), (600.0, Some(400.0)));
        // More than the capital: said as it is, not stopped at zero.
        assert_eq!((five.loss, five.remaining), (1_500.0, Some(-500.0)));
        assert_eq!(shocks(30_000.0, None)[0].remaining, None);
        assert_eq!(shocks(0.0, Some(1_000.0))[2].loss, 0.0);
    }

    #[test]
    fn the_margin_share_is_over_the_capital() {
        assert_eq!(margin_share(250.0, 1_000.0), Some(25.0));
        assert_eq!(margin_share(250.0, 0.0), None);
    }

    #[test]
    fn the_side_is_read_from_the_column() {
        assert_eq!(Side::of("BUY"), Some(Side::Buy));
        assert_eq!(Side::of("SELL"), Some(Side::Sell));
        assert_eq!(Side::of("buy"), None);
    }
}
