//! Crypto prices in euros (§ 4.4).

use serde_json::Value;

use crate::error::AppError;
use crate::market::candles::{Candle, Interval};
use crate::market::{Market, BINANCE};

const URL: &str = "https://data-api.binance.vision/api/v3/klines";
const TOPIC: &str = "klines";
const PAGE: usize = 1000;
const FIELDS: usize = 12;

/// `[0]` is the opening time in milliseconds, `[1]` to `[5]` are texts.
fn parse(body: &str) -> Option<Vec<(i64, Candle)>> {
    let rows: Vec<Vec<Value>> = serde_json::from_str(body).ok()?;
    rows.iter()
        .map(|row| {
            if row.len() != FIELDS {
                return None;
            }
            let figure = |index: usize| row[index].as_str()?.parse::<f64>().ok();
            let open_time = row[0].as_i64()?;
            Some((
                open_time,
                Candle {
                    t: open_time.div_euclid(1000),
                    o: figure(1)?,
                    h: figure(2)?,
                    l: figure(3)?,
                    c: figure(4)?,
                    v: figure(5)?,
                },
            ))
        })
        .collect()
}

/// Binance's answer for a pair it does not list, e.g. `QNTEUR`.
fn is_unknown_symbol(status: u16, body: &str) -> bool {
    status == 400
        && serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|answer| answer["code"].as_i64())
            == Some(INVALID_SYMBOL)
}

const INVALID_SYMBOL: i64 = -1121;

impl Market {
    /// Whether Binance lists `symbol`. A pair it does not list is not a failure.
    pub async fn binance_lists(&self, symbol: &str) -> Result<bool, AppError> {
        let url = format!(
            "{URL}?symbol={}&interval={}&limit=1",
            urlencoding::encode(symbol),
            Interval::D1.as_str()
        );
        let response = self.fetch(BINANCE, TOPIC, self.http.get(url)).await?;
        if is_unknown_symbol(response.status, &response.body) {
            return Ok(false);
        }
        if response.status >= 400 {
            let message = format!("HTTP {}: {}", response.status, response.body);
            self.errors.record_error(BINANCE, TOPIC, &message).await;
            return Err(AppError::Market {
                r#source: BINANCE.into(),
                message: format!("HTTP {}", response.status),
            });
        }
        match parse(&response.body) {
            Some(rows) => Ok(!rows.is_empty()),
            None => {
                let message = format!("{symbol} : réponse inattendue : {}", response.body);
                Err(self.unusable(BINANCE, TOPIC, message).await)
            }
        }
    }

    /// One page of candles from `start` (milliseconds).
    pub async fn binance_page(
        &self,
        symbol: &str,
        interval: Interval,
        start: i64,
        limit: usize,
    ) -> Result<Vec<(i64, Candle)>, AppError> {
        let url = format!(
            "{URL}?symbol={}&interval={}&startTime={start}&limit={limit}",
            urlencoding::encode(symbol),
            interval.as_str()
        );
        let response = self.send(BINANCE, TOPIC, self.http.get(url)).await?;
        if response.status >= 400 {
            return Err(AppError::Market {
                r#source: BINANCE.into(),
                message: format!("HTTP {}", response.status),
            });
        }
        match parse(&response.body) {
            Some(rows) => Ok(rows),
            None => {
                let message = format!("{symbol} : réponse inattendue : {}", response.body);
                Err(self.unusable(BINANCE, TOPIC, message).await)
            }
        }
    }

    /// Every candle from `from` (unix seconds) to now.
    pub async fn binance_history(
        &self,
        symbol: &str,
        interval: Interval,
        from: i64,
    ) -> Result<Vec<Candle>, AppError> {
        let mut candles = Vec::new();
        let mut start = from.max(0) * 1000;
        loop {
            let page = self.binance_page(symbol, interval, start, PAGE).await?;
            let full = page.len() >= PAGE;
            let last = page.last().map(|(open_time, _)| *open_time);
            candles.extend(page.into_iter().map(|(_, candle)| candle));
            match last {
                Some(last) if full && last >= start => start = last + 1,
                _ => return Ok(candles),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_twelve_fields_of_a_candle() {
        let body =
            r#"[[1796000000000,"1.5","2","1","1.8","10.5",1796086399999,"0",1,"0","0","0"]]"#;
        let rows = parse(body).unwrap();
        assert_eq!(rows[0].0, 1_796_000_000_000);
        assert_eq!(rows[0].1.t, 1_796_000_000);
        assert_eq!(rows[0].1.v, 10.5);
        assert!(parse(r#"{"code":-1121}"#).is_none());
    }

    #[test]
    fn tells_an_unlisted_pair_from_a_failure() {
        let unlisted = r#"{"code":-1121,"msg":"Invalid symbol."}"#;
        assert!(is_unknown_symbol(400, unlisted));
        assert!(!is_unknown_symbol(429, unlisted));
        assert!(!is_unknown_symbol(
            400,
            r#"{"code":-1100,"msg":"Illegal characters"}"#
        ));
        assert!(!is_unknown_symbol(400, "<html>"));
    }

    #[tokio::test]
    #[ignore = "uses the network"]
    async fn reads_two_daily_candles_of_bitcoin() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = crate::db::Db::open_in_memory().unwrap();
        let errors = crate::error::ErrorLog::new(db.clone(), || {});
        let market = Market::new(db, errors).unwrap();
        let rows = market
            .binance_page("BTCEUR", Interval::D1, 0, 2)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
    }
}
