use std::sync::Arc;

use serde::{Serialize, Serializer};

use crate::db::{repo, Db};

const ERROR_MESSAGE_MAX_CHARS: usize = 500;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("network error: {0}")]
    Http(reqwest::Error),
    #[error("Trade Republic error on {topic}: {message}")]
    Tr { topic: String, message: String },
    #[error("market data error from {source}: {message}")]
    Market {
        // Raw identifier: this names the data provider, not an underlying error.
        r#source: String,
        message: String,
    },
    #[error("credential store error: {0}")]
    Secret(String),
    #[error("not connected")]
    NotConnected,
    #[error("{0}")]
    Invalid(String),
}

impl From<reqwest::Error> for AppError {
    fn from(error: reqwest::Error) -> Self {
        // The URL may carry identifiers that must not reach the screen or the log.
        AppError::Http(error.without_url())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// Journal of failed calls, stored in `app_errors`.
#[derive(Clone)]
pub struct ErrorLog {
    db: Db,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl ErrorLog {
    pub fn new(db: Db, on_change: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            db,
            on_change: Arc::new(on_change),
        }
    }

    /// `message` must never contain a secret.
    pub async fn record_error(&self, source: &str, topic: &str, message: &str) {
        tracing::warn!(source, topic, "external call failed");
        let ts = chrono::Utc::now().timestamp();
        let source = source.to_owned();
        let topic = topic.to_owned();
        let message: String = message.chars().take(ERROR_MESSAGE_MAX_CHARS).collect();
        let written = self
            .db
            .call(move |conn| repo::app_error_insert(conn, ts, &source, &topic, &message))
            .await;
        match written {
            Ok(()) => (self.on_change)(),
            Err(error) => tracing::error!(%error, "could not write to app_errors"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn record_error_keeps_at_most_500_rows() {
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db.clone(), || {});
        for i in 0..510 {
            log.record_error("APP", "test", &format!("error {i}")).await;
        }
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 1000))
            .await
            .unwrap();
        assert_eq!(rows.len(), 500);
        assert_eq!(rows[0].message, "error 509");
        assert_eq!(rows[499].message, "error 10");
    }

    #[tokio::test]
    async fn record_error_accepts_the_radar_feeds() {
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db.clone(), || {});
        for feed in crate::market::macro_data::FEEDS {
            log.record_error(feed.source, "macro", "HTTP 503").await;
        }
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 10))
            .await
            .unwrap();
        assert_eq!(rows.len(), crate::market::macro_data::FEEDS.len());
    }

    #[tokio::test]
    async fn record_error_accepts_the_anthropic_source() {
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db.clone(), || {});
        log.record_error(
            "ANTHROPIC",
            "messages",
            "401 authentication_error : refused",
        )
        .await;
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 1))
            .await
            .unwrap();
        assert_eq!(rows[0].source, "ANTHROPIC");
    }

    #[tokio::test]
    async fn record_error_truncates_long_messages() {
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db.clone(), || {});
        log.record_error("APP", "test", &"é".repeat(600)).await;
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 1))
            .await
            .unwrap();
        assert_eq!(rows[0].message.chars().count(), 500);
    }
}
