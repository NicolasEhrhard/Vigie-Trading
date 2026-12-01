//! Local price alerts (§ 7.10), checked at every Trade Republic price.

use chrono::Utc;
use serde::Serialize;

use crate::db::{repo, Db};
use crate::error::AppError;

pub const ABOVE: &str = "ABOVE";
pub const BELOW: &str = "BELOW";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Triggered {
    pub isin: String,
    pub name: String,
    pub direction: String,
    /// The price set by the user.
    pub price: f64,
}

impl Triggered {
    /// Text of the Windows notification.
    pub fn message(&self) -> String {
        let verb = if self.direction == ABOVE {
            "a dépassé"
        } else {
            "est passé sous"
        };
        format!("Le cours {verb} {}", euros(self.price))
    }
}

/// Marks and returns the alerts reached by `price`. Each triggers only once.
pub async fn check(db: &Db, isin: &str, price: f64) -> Result<Vec<Triggered>, AppError> {
    let isin = isin.to_owned();
    db.call(move |conn| {
        let reached = repo::alerts_trigger(conn, &isin, price, Utc::now().timestamp())?;
        if reached.is_empty() {
            return Ok(Vec::new());
        }
        let name = repo::instrument_get(conn, &isin)?.map_or_else(|| isin.clone(), |row| row.name);
        Ok(reached
            .into_iter()
            .map(|alert| Triggered {
                isin: isin.clone(),
                name: name.clone(),
                direction: alert.direction,
                price: alert.price,
            })
            .collect())
    })
    .await
}

/// « 1 234,50 € », as the screen writes it.
fn euros(value: f64) -> String {
    let text = format!("{:.2}", value.abs());
    let (whole, cents) = text.split_once('.').unwrap_or((&text, "00"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(digit);
    }
    let sign = if value < 0.0 { "\u{2212}" } else { "" };
    format!("{sign}{grouped},{cents}\u{a0}€")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_prices_in_french() {
        assert_eq!(euros(64.0), "64,00\u{a0}€");
        assert_eq!(euros(1234567.5), "1\u{202f}234\u{202f}567,50\u{a0}€");
    }

    #[tokio::test]
    async fn triggers_each_alert_once_when_its_price_is_reached() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            repo::alert_insert(conn, "X", ABOVE, 64.0, 1)?;
            repo::alert_insert(conn, "X", BELOW, 52.0, 1)?;
            repo::alert_insert(conn, "Y", ABOVE, 1.0, 1)
        })
        .await
        .unwrap();
        assert!(check(&db, "X", 63.99).await.unwrap().is_empty());
        let reached = check(&db, "X", 64.0).await.unwrap();
        assert_eq!(reached.len(), 1);
        assert_eq!(reached[0].message(), "Le cours a dépassé 64,00\u{a0}€");
        assert!(check(&db, "X", 70.0).await.unwrap().is_empty());
        let fall = check(&db, "X", 50.0).await.unwrap();
        assert_eq!(fall[0].message(), "Le cours est passé sous 52,00\u{a0}€");
        let left = db
            .call(|conn| repo::alerts_active(conn, "X"))
            .await
            .unwrap();
        assert!(left.is_empty());
        let followed = db.call(|conn| repo::alert_isins(conn)).await.unwrap();
        assert_eq!(followed, ["Y"]);
    }
}
