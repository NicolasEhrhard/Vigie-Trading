use std::sync::Arc;

use serde::{Serialize, Serializer};

use crate::broker::catalogue;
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
    #[error("La base de données vient d'une version plus récente de Vigie (version {0}).")]
    NewerDatabase(i64),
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

/// Told the source of each failure written.
type SourceHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Journal of failed calls, stored in `app_errors`.
#[derive(Clone)]
pub struct ErrorLog {
    db: Db,
    on_change: Arc<dyn Fn() + Send + Sync>,
    /// Told the source of each failure written.
    on_source: Option<SourceHook>,
}

impl ErrorLog {
    pub fn new(db: Db, on_change: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            db,
            on_change: Arc::new(on_change),
            on_source: None,
        }
    }

    /// Tells `hook` the source of every failure written, once it is.
    #[must_use]
    pub fn on_source(mut self, hook: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.on_source = Some(Arc::new(hook));
        self
    }

    /// `message` must never contain a secret.
    pub async fn record_error(&self, source: &str, topic: &str, message: &str) {
        tracing::warn!(source, topic, "external call failed");
        let ts = chrono::Utc::now().timestamp();
        // The table has no list of sources: this is where they are checked (PLAN-7 D4). A
        // failure is never lost for want of a name; it is written under `APP`.
        let (source, topic, message) = if catalogue::error_source_known(source) {
            (source.to_owned(), topic.to_owned(), message.to_owned())
        } else {
            (
                "APP".to_owned(),
                "source inconnue".to_owned(),
                format!("{source} / {topic} : {message}"),
            )
        };
        let message: String = message.chars().take(ERROR_MESSAGE_MAX_CHARS).collect();
        let written_source = source.clone();
        let written = self
            .db
            .call(move |conn| repo::app_error_insert(conn, ts, &source, &topic, &message))
            .await;
        match written {
            Ok(()) => {
                (self.on_change)();
                if let Some(hook) = &self.on_source {
                    hook(&written_source);
                }
            }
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
    async fn record_error_keeps_a_failure_of_an_unknown_source_under_app() {
        let db = Db::open_in_memory().unwrap();
        let log = ErrorLog::new(db.clone(), || {});
        log.record_error("INCONNU", "login", "refusé").await;
        log.record_error("ECB", "rates", "ok").await;
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 2))
            .await
            .unwrap();
        assert_eq!(rows[0].source, "ECB");
        assert_eq!(rows[1].source, "APP");
        assert_eq!(rows[1].topic, "source inconnue");
        assert_eq!(rows[1].message, "INCONNU / login : refusé");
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
