//! Positions by weighted average cost (§ 6.2).

use crate::domain::classify::Kind;

/// Quantities closer to zero than this count as zero.
const NO_QUANTITY: f64 = 1e-9;
/// Largest difference with Trade Republic that is not reported.
const QUANTITY_TOLERANCE: f64 = 1e-6;

/// One operation on an instrument, in one account.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Movement {
    /// Unix seconds UTC.
    pub ts: i64,
    pub kind: Kind,
    pub shares: f64,
    /// In euros: paid for a buy, received for a sale or a dividend.
    pub amount: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Position {
    pub qty: f64,
    /// Average cost of one share held.
    pub pru: f64,
    pub realized: f64,
    pub dividends: f64,
}

/// `movements` must be in date order.
pub fn position<'a>(movements: impl IntoIterator<Item = &'a Movement>) -> Position {
    let mut result = Position::default();
    for movement in movements {
        match movement.kind {
            Kind::Buy => {
                let qty = result.qty + movement.shares;
                if qty >= NO_QUANTITY {
                    result.pru = (result.pru * result.qty + movement.amount) / qty;
                }
                result.qty = qty;
            }
            Kind::Sell => {
                result.realized += movement.amount - result.pru * movement.shares;
                result.qty -= movement.shares;
            }
            Kind::Dividend => result.dividends += movement.amount,
            Kind::Ignore => {}
        }
        if result.qty < NO_QUANTITY {
            result.qty = 0.0;
            result.pru = 0.0;
        }
    }
    result
}

/// Whether the computed quantity disagrees with the one given by Trade Republic.
pub fn quantities_differ(computed: f64, trade_republic: f64) -> bool {
    (computed - trade_republic).abs() > QUANTITY_TOLERANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movement(ts: i64, kind: Kind, shares: f64, amount: f64) -> Movement {
        Movement {
            ts,
            kind,
            shares,
            amount,
        }
    }

    fn near(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    #[test]
    fn weighted_average_cost() {
        let mut movements = vec![movement(1, Kind::Buy, 10.0, 1001.0)];
        assert!(near(position(&movements).pru, 100.10));

        movements.push(movement(2, Kind::Buy, 10.0, 1201.0));
        let after_second_buy = position(&movements);
        assert!(near(after_second_buy.pru, 110.10));
        assert!(near(after_second_buy.qty, 20.0));

        movements.push(movement(3, Kind::Sell, 5.0, 600.0));
        let after_sale = position(&movements);
        assert!(near(after_sale.pru, 110.10));
        assert!(near(after_sale.qty, 15.0));
        assert!(near(after_sale.realized, 600.0 - 5.0 * 110.10));
    }

    #[test]
    fn selling_everything_resets_the_cost() {
        let movements = [
            movement(1, Kind::Buy, 0.3, 30.0),
            movement(2, Kind::Dividend, 0.0, 2.0),
            movement(3, Kind::Sell, 0.1, 11.0),
            movement(4, Kind::Sell, 0.2, 22.0),
        ];
        let result = position(&movements);
        assert_eq!((result.qty, result.pru), (0.0, 0.0));
        assert!(near(result.dividends, 2.0));
    }

    #[test]
    fn reports_only_real_differences() {
        assert!(!quantities_differ(1.0, 1.000_000_5));
        assert!(quantities_differ(1.0, 1.001));
    }
}
