//! The price of a day, read in a series of closes.

use std::collections::BTreeMap;

use chrono::NaiveDate;

/// A close older than this many days does not give the price of a day.
const STALE_DAYS: i64 = 7;

/// The last close not after `day`, when it is recent enough.
pub(crate) fn close_at(closes: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<f64> {
    let (found, close) = closes.range(..=day).next_back()?;
    ((day - *found).num_days() <= STALE_DAYS).then_some(*close)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn the_last_close_gives_the_price_while_it_is_recent() {
        let closes = BTreeMap::from([(day("2026-03-02"), 10.0), (day("2026-03-06"), 12.0)]);
        assert_eq!(close_at(&closes, day("2026-03-06")), Some(12.0));
        // A Sunday: the close of the Friday.
        assert_eq!(close_at(&closes, day("2026-03-08")), Some(12.0));
        // Before the first close, and long after the last: no price.
        assert_eq!(close_at(&closes, day("2026-03-01")), None);
        assert_eq!(close_at(&closes, day("2026-03-14")), None);
    }
}
