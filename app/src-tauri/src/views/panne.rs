//! What a failure of a broker means for the person: why, in plain words, and what to try.

use serde::Serialize;

use crate::db::repo::AppErrorRow;

const DETAIL_MAX_CHARS: usize = 160;

/// What to try first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Remedy {
    /// Read again.
    Sync,
    /// Open the session again.
    Reconnect,
    /// Nothing helps but time.
    Wait,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    /// Unix seconds.
    pub at: i64,
    /// One or two sentences for the screen.
    pub reason: String,
    pub remedy: Remedy,
}

/// What was being read, as the person knows it.
fn subject(topic: &str) -> &'static str {
    match topic {
        "compactPortfolioByType" | "positions" => "tes positions",
        "export" | "operations" => "tes opérations",
        "accountPairs" | "accounts" | "account" => "tes comptes",
        "prices" => "les cours de tes positions",
        "watchlist" => "ta liste de suivi",
        _ => "tes données",
    }
}

fn is_session(topic: &str) -> bool {
    matches!(
        topic,
        "session" | "login" | "login-process" | "authenticator-verification" | "websocket"
    )
}

/// The status of a message that starts with « HTTP 401: … ».
fn http_status(message: &str) -> Option<u16> {
    let after = message.split_once("HTTP ")?.1;
    after.get(..3)?.parse().ok()
}

/// The message of the broker, when it is a sentence and not a raw answer.
fn detail(message: &str) -> Option<String> {
    // « market data error from IG: … » is for the journal.
    let said = match message.strip_prefix("market data error from ") {
        Some(rest) => rest.split_once(": ").map_or(rest, |(_, said)| said),
        None => message,
    }
    .trim()
    .trim_end_matches('.');
    let raw = said.is_empty() || said.contains(['{', '<']) || said.starts_with("network error");
    (!raw).then(|| said.chars().take(DETAIL_MAX_CHARS).collect())
}

/// The name of a service that is not a broker, and what may be out of date without it.
pub fn service(source: &str) -> (&'static str, &'static str) {
    match source {
        "YAHOO" => ("Yahoo", "cours, graphiques, dates de résultats, fonds"),
        "BINANCE" => ("Binance", "cours des cryptomonnaies"),
        "OPENFIGI" => ("OpenFIGI", "identification des titres"),
        "ANTHROPIC" => ("Claude", "analyses et assistant"),
        "GOOGLE_NEWS" => ("Google Actualités", "actualités"),
        "TREASURY" => ("Le Trésor américain", "taux"),
        "ECB" => ("La Banque centrale européenne", "taux de change"),
        "TRADINGVIEW" => ("TradingView", "screener et recherche de titres"),
        _ => ("Vigie", "une lecture interne"),
    }
}

pub fn explain(broker: &str, error: &AppErrorRow) -> Failure {
    let what = subject(&error.topic);
    let message = error.message.as_str();
    let silent = message == "Aucune réponse" || message.contains("network error");
    let (reason, remedy) = match http_status(message) {
        Some(401 | 403) => (
            format!("{broker} n'accepte plus ta session : reconnecte-toi."),
            Remedy::Reconnect,
        ),
        Some(429) => (
            format!("{broker} a reçu trop de demandes : attends quelques minutes."),
            Remedy::Wait,
        ),
        Some(status) if status >= 500 => (
            format!("{broker} a une panne de son côté (erreur {status}) : réessaie plus tard."),
            Remedy::Wait,
        ),
        _ if silent && is_session(&error.topic) => (
            format!("{broker} n'a pas répondu à la connexion. Vérifie ta connexion Internet."),
            Remedy::Reconnect,
        ),
        _ if silent => (
            format!("{broker} n'a pas répondu en lisant {what}."),
            Remedy::Sync,
        ),
        status => {
            let why = detail(message)
                .or_else(|| status.map(|status| format!("erreur {status}")))
                .map_or(String::new(), |why| format!(" : {why}"));
            if is_session(&error.topic) {
                (
                    format!("La connexion à {broker} a échoué{why}."),
                    Remedy::Reconnect,
                )
            } else {
                (format!("Vigie n'a pas pu lire {what}{why}."), Remedy::Sync)
            }
        }
    };
    Failure {
        at: error.ts,
        reason,
        remedy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(topic: &str, message: &str) -> (String, Remedy) {
        let failure = explain(
            "Courtier",
            &AppErrorRow {
                ts: 1,
                source: "X".into(),
                topic: topic.into(),
                message: message.into(),
            },
        );
        (failure.reason, failure.remedy)
    }

    #[test]
    fn says_why_and_what_to_try() {
        let cases = [
            (
                "compactPortfolioByType",
                "Aucune réponse",
                "Courtier n'a pas répondu en lisant tes positions.",
                Remedy::Sync,
            ),
            (
                "session",
                "HTTP 401: {\"errors\":[]}",
                "Courtier n'accepte plus ta session : reconnecte-toi.",
                Remedy::Reconnect,
            ),
            (
                "export",
                "HTTP 429: {}",
                "Courtier a reçu trop de demandes : attends quelques minutes.",
                Remedy::Wait,
            ),
            (
                "export",
                "HTTP 503: <html>",
                "Courtier a une panne de son côté (erreur 503) : réessaie plus tard.",
                Remedy::Wait,
            ),
            (
                "positions",
                "market data error from IG: Compte refusé.",
                "Vigie n'a pas pu lire tes positions : Compte refusé.",
                Remedy::Sync,
            ),
            (
                "login",
                "network error: error sending request",
                "Courtier n'a pas répondu à la connexion. Vérifie ta connexion Internet.",
                Remedy::Reconnect,
            ),
        ];
        for (topic, message, reason, remedy) in cases {
            assert_eq!(said(topic, message), (reason.to_owned(), remedy), "{topic}");
        }
    }

    #[test]
    fn never_shows_a_raw_answer() {
        let (reason, _) = said("export", "HTTP 400: {\"errors\":[{\"errorCode\":\"X\"}]}");
        assert_eq!(reason, "Vigie n'a pas pu lire tes opérations : erreur 400.");
        let (reason, _) = said("accountPairs", "{\"errors\":[]}");
        assert_eq!(reason, "Vigie n'a pas pu lire tes comptes.");
    }
}
