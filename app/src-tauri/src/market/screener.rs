//! The companies of the Screener, read one exchange at a time and kept a day in
//! `market_documents`, under the code of the exchange.

use chrono::Utc;
use serde_json::{json, Value};

use crate::db::repo;
use crate::domain::screener::{read_page, Line, Place};
use crate::error::AppError;
use crate::market::{Market, YAHOO};

pub const SCREENER: &str = "screener";
pub const MAX_AGE: i64 = 24 * 3600;
const PAGE: usize = 250;
/// Far above what an exchange holds: only stops an answer that would never end.
const MAX_LINES: usize = 3_000;
const FIELDS: [&str; 14] = [
    "ticker",
    "companyshortname",
    "sector",
    "intradaymarketcap",
    "intradayprice",
    "avgdailyvol3m",
    "totalrevenues.lasttwelvemonths",
    "netincomemargin.lasttwelvemonths",
    "totalrevenues1yrgrowth.lasttwelvemonths",
    "epsgrowth.lasttwelvemonths",
    "netdebtebitda.lasttwelvemonths",
    "ebitda.lasttwelvemonths",
    "peratio.lasttwelvemonths",
    "forward_dividend_yield",
];

fn question(place: &Place, offset: usize) -> Value {
    let mut fields = FIELDS.to_vec();
    fields.push("consecutive_years_of_dividend_growth_count");
    json!({
        "size": PAGE,
        "offset": offset,
        "sortField": "intradaymarketcap",
        "sortType": "DESC",
        "quoteType": "EQUITY",
        "includeFields": fields,
        "query": { "operator": "AND", "operands": [
            { "operator": "eq", "operands": ["region", place.region] },
            { "operator": "eq", "operands": ["exchange", place.code] },
            { "operator": "gt", "operands": ["intradaymarketcap", place.min_cap] },
            { "operator": "gt", "operands": ["avgdailyvol3m", place.min_volume] },
        ]},
        "userId": "",
        "userIdLang": "en-US",
    })
}

impl Market {
    /// Reads an exchange again and keeps it whole: a failure leaves what was kept.
    pub async fn update_screener(&self, place: &'static Place) -> Result<(), AppError> {
        let failed = || AppError::Market {
            r#source: YAHOO.into(),
            message: format!("{} : lecture impossible", place.label),
        };
        let mut lines: Vec<Line> = Vec::new();
        let mut offset = 0;
        loop {
            let answer = self
                .yahoo_screen(place.code, &question(place, offset), SCREENER)
                .await
                .map_err(|_| failed())?;
            let Some((total, read, page)) = read_page(place, &answer) else {
                let message = format!("{} : réponse inattendue", place.code);
                return Err(self.unusable(YAHOO, SCREENER, message).await);
            };
            lines.extend(page);
            offset += read;
            if read == 0 || offset >= total.min(MAX_LINES) {
                break;
            }
        }
        if lines.is_empty() {
            let message = format!("{} : aucune société", place.code);
            return Err(self.unusable(YAHOO, SCREENER, message).await);
        }
        let text =
            serde_json::to_string(&lines).map_err(|error| AppError::Invalid(error.to_string()))?;
        let now = Utc::now().timestamp();
        self.db
            .call(move |conn| {
                repo::market_document_save(conn, YAHOO, place.code, SCREENER, &text, now)
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::domain::screener::PLACES;
    use crate::error::ErrorLog;

    #[test]
    fn asks_for_one_exchange_from_an_offset() {
        let asked = question(&PLACES[0], 250);
        assert_eq!(asked["offset"], 250);
        assert_eq!(
            asked.pointer("/query/operands/1/operands/1").unwrap(),
            "PAR"
        );
    }

    /// `cargo test real_screener -- --ignored --nocapture`: asks Yahoo for real.
    #[tokio::test]
    #[ignore = "asks Yahoo"]
    async fn real_screener() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let market = Market::new(db.clone(), ErrorLog::new(db.clone(), || {})).unwrap();
        let start = std::time::Instant::now();
        for place in &PLACES {
            market.update_screener(place).await.unwrap();
            println!("{} {:?}", place.label, start.elapsed());
        }
        let view = db
            .call(|conn| {
                crate::views::screener::build(
                    conn,
                    &crate::db::repo::Whose::Every,
                    Utc::now().timestamp(),
                )
            })
            .await
            .unwrap();
        let text = serde_json::to_string(&view).unwrap();
        println!("{} octets", text.len());
        if let Some(path) = std::env::var_os("SCREENER_OUT") {
            std::fs::write(path, text).unwrap();
        }
    }
}
