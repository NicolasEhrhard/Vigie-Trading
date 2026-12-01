//! The requests to Claude, made by the core only. The screen never contacts Anthropic.
//! They go either to the Anthropic Messages API (§ 4.3) with a key of the user, or through
//! Claude Code with their subscription (`claude_code`). The API key is read from the
//! credential store for each call, and appears in no log, error message or answer.

use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{repo, Db};
use crate::error::{AppError, ErrorLog};
use crate::secrets::API_KEY_PREFIX as KEY_PREFIX;

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const API_BETA: &str = "server-side-fallback-2026-07-01";
/// A web search analysis can take several minutes.
const HTTP_TIMEOUT: Duration = Duration::from_secs(600);
pub const MAX_TOKENS: u32 = 16_000;
const MAX_CONTINUATIONS: usize = 4;
const ERROR_MESSAGE_CHARS: usize = 300;
const MIN_KEY_REDACTED: usize = 8;

pub const OPUS: &str = "claude-opus-5-5";
pub const SONNET: &str = "claude-sonnet-5-5";

pub const MSG_KEY_REFUSED: &str = "Clé API refusée. Vérifie-la dans les réglages de Claude.";
pub const MSG_TOO_MANY: &str = "Trop de demandes. Réessaie dans une minute.";
pub const MSG_OVERLOADED: &str =
    "Le service de Claude est surchargé ou indisponible. Réessaie plus tard.";
pub const MSG_UNREACHABLE: &str = "Impossible de joindre Claude. Vérifie la connexion Internet.";
pub const MSG_REFUSAL: &str = "Claude n'a pas pu répondre à cette demande.";
const MSG_UNREADABLE: &str = "Claude a envoyé une réponse que l'application ne comprend pas.";

/// Errors that the screen recognises (§ 7.10).
pub const AI_NO_KEY: &str = "AI_NO_KEY";
pub const AI_NO_CONSENT: &str = "AI_NO_CONSENT";
pub const AI_BUSY: &str = "AI_BUSY";

pub mod claude_code;
pub mod mcp;

// ---- The two ways to reach Claude ----

/// The way chosen in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The API, billed by use on the key of the user.
    Api,
    /// Claude Code, within the limits of the subscription of the user.
    Subscription,
}

impl Mode {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "api" => Some(Self::Api),
            "subscription" => Some(Self::Subscription),
            _ => None,
        }
    }

    /// The setting that keeps the consent: the two ways do not send the data under the same
    /// terms, so each is accepted on its own.
    pub fn consent_setting(self) -> &'static str {
        match self {
            Self::Api => "ai.consent",
            Self::Subscription => "ai.consent_subscription",
        }
    }

    /// The model used while none was chosen. The lighter one spares the limits of a
    /// subscription.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::Api => OPUS,
            Self::Subscription => SONNET,
        }
    }
}

/// What one request needs to reach Claude. Not `Debug`, as it may hold the key.
pub enum Access {
    Key(String),
    Subscription,
}

impl Access {
    pub fn mode(&self) -> Mode {
        match self {
            Self::Key(_) => Mode::Api,
            Self::Subscription => Mode::Subscription,
        }
    }
}

pub mod analysis;
pub mod context;
pub mod prompts;
pub mod tools;

// ---- Answers ----

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Usage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    server_tool_use: Option<ServerToolUse>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ServerToolUse {
    web_search_requests: Option<u64>,
}

impl Usage {
    /// Tokens read, whether new, written to the cache or read from it.
    pub fn input_total(&self) -> u64 {
        self.input_tokens.unwrap_or(0)
            + self.cache_creation_input_tokens.unwrap_or(0)
            + self.cache_read_input_tokens.unwrap_or(0)
    }

    pub fn output(&self) -> u64 {
        self.output_tokens.unwrap_or(0)
    }

    pub fn web_searches(&self) -> u64 {
        self.server_tool_use
            .as_ref()
            .and_then(|usage| usage.web_search_requests)
            .unwrap_or(0)
    }
}

/// One answer of the API. `content` is kept as received, to be sent back as is.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ApiResponse {
    #[serde(default)]
    pub model: String,
    pub stop_reason: Option<String>,
    #[serde(default)]
    pub content: Vec<Value>,
    #[serde(default)]
    pub usage: Usage,
}

impl ApiResponse {
    pub fn stopped_for(&self, reason: &str) -> bool {
        self.stop_reason.as_deref() == Some(reason)
    }

    /// The blocks of one type, in order.
    pub fn blocks<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Value> {
        self.content
            .iter()
            .filter(move |block| block["type"].as_str() == Some(kind))
    }

    /// The message to add to the conversation to continue this answer.
    pub fn assistant_message(&self) -> Value {
        json!({ "role": "assistant", "content": self.content })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub title: String,
    pub url: String,
}

/// The text of the answers, with a mark ` [n]` after each cited passage, and the sources
/// in order of first appearance (§ 4.3).
pub fn read_text(responses: &[ApiResponse]) -> (String, Vec<Source>) {
    let mut text = String::new();
    let mut sources: Vec<Source> = Vec::new();
    for response in responses {
        for block in response.blocks("text") {
            text.push_str(block["text"].as_str().unwrap_or(""));
            let mut marked: Vec<usize> = Vec::new();
            for citation in block["citations"].as_array().into_iter().flatten() {
                if citation["type"].as_str() != Some("web_search_result_location") {
                    continue;
                }
                let Some(url) = citation["url"].as_str() else {
                    continue;
                };
                let number = match sources.iter().position(|source| source.url == url) {
                    Some(index) => index + 1,
                    None => {
                        sources.push(Source {
                            title: citation["title"].as_str().unwrap_or(url).to_owned(),
                            url: url.to_owned(),
                        });
                        sources.len()
                    }
                };
                if !marked.contains(&number) {
                    marked.push(number);
                    text.push_str(&format!(" [{number}]"));
                }
            }
        }
    }
    (text, sources)
}

// ---- Cost ----

/// Estimated cost in dollars, with the prices of 2026-11-03; `None` for another model.
pub fn cost_usd(model: &str, usage: &Usage) -> Option<f64> {
    let (input, output) = if model.starts_with(OPUS) {
        (4.0, 20.0)
    } else if model.starts_with(SONNET) {
        (2.0, 10.0)
    } else {
        return None;
    };
    let tokens = usage.input_tokens.unwrap_or(0) as f64
        + usage.cache_creation_input_tokens.unwrap_or(0) as f64 * 1.25
        + usage.cache_read_input_tokens.unwrap_or(0) as f64 * 0.1;
    Some(
        tokens * input / 1e6
            + usage.output_tokens.unwrap_or(0) as f64 * output / 1e6
            + usage.web_searches() as f64 * 0.01,
    )
}

/// What a whole request used, over all its calls.
#[derive(Debug, Clone, Default)]
pub struct Tally {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub web_searches: u64,
    cost: f64,
    cost_unknown: bool,
    /// The model of the last answer.
    pub model: String,
}

impl Tally {
    fn add(&mut self, response: &ApiResponse) {
        self.input_tokens += response.usage.input_total();
        self.output_tokens += response.usage.output();
        self.web_searches += response.usage.web_searches();
        match cost_usd(&response.model, &response.usage) {
            Some(cost) => self.cost += cost,
            None => self.cost_unknown = true,
        }
        self.model.clone_from(&response.model);
    }

    /// Adds a request made with the subscription: it is counted, and nothing is billed.
    fn add_included(&mut self, model: &str, input: u64, output: u64, web_searches: u64) {
        self.input_tokens += input;
        self.output_tokens += output;
        self.web_searches += web_searches;
        model.clone_into(&mut self.model);
    }

    pub fn tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }

    /// `None` when an answer came from a model without a known price.
    pub fn cost_usd(&self) -> Option<f64> {
        (!self.cost_unknown).then_some(self.cost)
    }

    /// The line of `ai_usage` for this request; `None` when it used nothing.
    pub fn usage_row(&self, feature: &'static str, ts: i64) -> Option<repo::UsageRow> {
        (self.tokens() > 0).then(|| repo::UsageRow {
            ts,
            feature: feature.to_owned(),
            model: self.model.clone(),
            input_tokens: self.input_tokens as i64,
            output_tokens: self.output_tokens as i64,
            web_searches: self.web_searches as i64,
            cost_usd: self.cost_usd(),
        })
    }

    /// Writes the request in `ai_usage`, if it used anything.
    pub async fn record(&self, db: &Db, feature: &'static str, ts: i64) {
        let Some(row) = self.usage_row(feature, ts) else {
            return;
        };
        if let Err(error) = db.call(move |conn| repo::ai_usage_insert(conn, &row)).await {
            tracing::error!(%error, "could not write to ai_usage");
        }
    }
}

// ---- Requests ----

/// What is sent for one request.
pub struct Request {
    pub model: String,
    /// One of the constants of `prompts`; absent for the test of the connection.
    pub system: Option<&'static str>,
    pub effort: &'static str,
    pub max_tokens: u32,
    pub tools: Vec<Value>,
    pub messages: Vec<Value>,
}

/// The JSON body (§ 4.3). `temperature`, `top_p`, `top_k`, `thinking` and `stream` are
/// never sent.
pub fn request_body(request: &Request) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "output_config": { "effort": request.effort },
        "fallbacks": "default",
        "messages": request.messages,
    });
    if let Some(system) = request.system {
        body["system"] = json!([{
            "type": "text",
            "text": system,
            "cache_control": { "type": "ephemeral" }
        }]);
    }
    if !request.tools.is_empty() {
        body["tools"] = json!(request.tools);
    }
    body
}

/// The web search of the API, with at most `max_uses` searches.
pub fn web_search_tool(max_uses: u32) -> Value {
    json!({
        "type": "web_search_20260209",
        "name": "web_search",
        "max_uses": max_uses,
        "user_location": { "type": "approximate", "country": "FR", "timezone": "Europe/Paris" }
    })
}

/// The tools of a request: its own, then the web search when it is allowed.
pub fn with_web_search(mut own: Vec<Value>, web_search: bool, max_uses: u32) -> Vec<Value> {
    if web_search {
        own.push(web_search_tool(max_uses));
    }
    own
}

/// The choices of the settings of Claude (§ 5).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub model: String,
    pub web_search: bool,
}

pub fn read_options(conn: &rusqlite::Connection, mode: Mode) -> Result<Options, AppError> {
    let model = repo::setting_get(conn, "ai.model")?
        .filter(|model| model == OPUS || model == SONNET)
        .unwrap_or_else(|| mode.default_model().to_owned());
    let web_search = repo::setting_get(conn, "ai.web_search")?.is_none_or(|value| value != "0");
    Ok(Options { model, web_search })
}

// ---- Errors ----

/// Hides anything that looks like an API key.
pub fn redact(text: &str, key: &str) -> String {
    // A real key is long; a short one would damage ordinary words.
    let mut text = if key.len() < MIN_KEY_REDACTED {
        text.to_owned()
    } else {
        text.replace(key, "[clé masquée]")
    };
    while let Some(start) = text.to_ascii_lowercase().find(KEY_PREFIX) {
        let end = text[start..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .map_or(text.len(), |offset| start + offset);
        text.replace_range(start..end, "[clé masquée]");
    }
    text
}

/// The message for the screen and the line for the journal of an HTTP error (§ 4.3).
pub fn failure_messages(status: u16, body: &str, key: &str) -> (String, String) {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let kind = parsed["error"]["type"].as_str().unwrap_or("unknown");
    let detail = match parsed["error"]["message"].as_str() {
        Some(message) => message.to_owned(),
        None => body.chars().take(ERROR_MESSAGE_CHARS).collect(),
    };
    let detail = redact(&detail, key);
    let shown = match status {
        401 | 403 => MSG_KEY_REFUSED.to_owned(),
        429 => MSG_TOO_MANY.to_owned(),
        500.. => MSG_OVERLOADED.to_owned(),
        _ => {
            let short: String = detail.chars().take(ERROR_MESSAGE_CHARS).collect();
            format!("Claude a refusé la demande : {short}")
        }
    };
    (shown, format!("{status} {kind} : {detail}"))
}

// ---- The client ----

/// The HTTP client of Claude: no cookie store, long time limit.
pub struct Claude {
    http: reqwest::Client,
    url: String,
    errors: ErrorLog,
}

impl Claude {
    pub fn new(errors: ErrorLog) -> Result<Self, AppError> {
        Self::with_url(errors, API_URL)
    }

    /// For the tests, which talk to a server of this computer.
    pub fn with_url(errors: ErrorLog, url: &str) -> Result<Self, AppError> {
        Ok(Self {
            http: reqwest::Client::builder().timeout(HTTP_TIMEOUT).build()?,
            url: url.to_owned(),
            errors,
        })
    }

    async fn fail(&self, shown: &str, logged: &str) -> AppError {
        self.errors
            .record_error("ANTHROPIC", "messages", logged)
            .await;
        AppError::Invalid(shown.to_owned())
    }

    /// One call to the API. Every failure is recorded in `app_errors` and returned with the
    /// message of § 4.3. There is no automatic retry.
    pub async fn send(
        &self,
        key: &str,
        body: &Value,
        tally: &mut Tally,
    ) -> Result<ApiResponse, AppError> {
        let mut headers = HeaderMap::new();
        let Ok(mut secret) = HeaderValue::from_str(key) else {
            return Err(self
                .fail(MSG_KEY_REFUSED, "401 invalid_key : malformed key")
                .await);
        };
        secret.set_sensitive(true);
        headers.insert("x-api-key", secret);
        headers.insert("anthropic-version", HeaderValue::from_static(API_VERSION));
        headers.insert("anthropic-beta", HeaderValue::from_static(API_BETA));
        headers.insert("content-type", HeaderValue::from_static("application/json"));

        let started = Instant::now();
        let answer = self
            .http
            .post(&self.url)
            .headers(headers)
            .body(body.to_string())
            .send()
            .await;
        let response = match answer {
            Ok(response) => response,
            Err(error) => {
                let kind = if error.is_timeout() {
                    "time limit"
                } else {
                    "connection"
                };
                tracing::warn!(kind, "Claude could not be reached");
                return Err(self
                    .fail(MSG_UNREACHABLE, &format!("network : {kind}"))
                    .await);
            }
        };
        let status = response.status().as_u16();
        let Ok(text) = response.text().await else {
            return Err(self
                .fail(MSG_UNREACHABLE, "network : the answer was cut")
                .await);
        };
        tracing::info!(
            model = body["model"].as_str().unwrap_or(""),
            status,
            milliseconds = started.elapsed().as_millis() as u64,
            "Claude answered"
        );
        if status >= 300 {
            let (shown, logged) = failure_messages(status, &text, key);
            return Err(self.fail(&shown, &logged).await);
        }
        let Ok(parsed) = serde_json::from_str::<ApiResponse>(&text) else {
            return Err(self
                .fail(MSG_UNREADABLE, "200 unreadable : the answer is not JSON")
                .await);
        };
        tally.add(&parsed);
        tracing::info!(
            model = parsed.model.as_str(),
            input_tokens = parsed.usage.input_total(),
            output_tokens = parsed.usage.output(),
            "Claude usage"
        );
        if parsed.stopped_for("refusal") {
            return Err(self
                .fail(MSG_REFUSAL, "200 refusal : stop_reason refusal")
                .await);
        }
        Ok(parsed)
    }

    /// A request that may be paused by the API: it is sent again, with what was received,
    /// at most 4 times. Returns every answer, in order.
    pub async fn complete(
        &self,
        key: &str,
        request: &Request,
        tally: &mut Tally,
    ) -> Result<Vec<ApiResponse>, AppError> {
        let mut messages = request.messages.clone();
        let mut responses: Vec<ApiResponse> = Vec::new();
        loop {
            let body = request_body(&Request {
                model: request.model.clone(),
                system: request.system,
                effort: request.effort,
                max_tokens: request.max_tokens,
                tools: request.tools.clone(),
                messages: messages.clone(),
            });
            let response = self.send(key, &body, tally).await?;
            let paused = response.stopped_for("pause_turn");
            if paused {
                messages.push(response.assistant_message());
            }
            responses.push(response);
            if !paused || responses.len() > MAX_CONTINUATIONS {
                return Ok(responses);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! A server of this computer that answers like the API, so that nothing leaves it.

    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    pub struct Mock {
        pub url: String,
        /// Headers and body of each request received.
        pub requests: Arc<Mutex<Vec<(String, String)>>>,
    }

    const NO_REPLY: &str =
        r#"{"type":"error","error":{"type":"api_error","message":"no reply left"}}"#;

    /// Answers each request with the next `(status, body)`, then with a 500.
    pub async fn serve(replies: Vec<(u16, String)>) -> Mock {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        tokio::spawn(async move {
            let mut replies = replies.into_iter();
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut received = Vec::new();
                let mut buffer = [0u8; 8192];
                let (head, body) = loop {
                    let Ok(count) = socket.read(&mut buffer).await else {
                        break (String::new(), String::new());
                    };
                    if count == 0 {
                        break (String::new(), String::new());
                    }
                    received.extend_from_slice(&buffer[..count]);
                    let text = String::from_utf8_lossy(&received).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|line| {
                                line.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|value| value.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if body.len() >= length {
                            break (head.to_owned(), body.to_owned());
                        }
                    }
                };
                log.lock().unwrap().push((head, body));
                let (status, reply) = replies.next().unwrap_or((500, NO_REPLY.to_owned()));
                let answer = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        Mock { url, requests }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64) -> Usage {
        Usage {
            input_tokens: Some(input),
            output_tokens: Some(output),
            ..Usage::default()
        }
    }

    fn request(web_search: bool) -> Request {
        Request {
            model: OPUS.to_owned(),
            system: Some("consigne"),
            effort: "high",
            max_tokens: MAX_TOKENS,
            tools: with_web_search(Vec::new(), web_search, 8),
            messages: vec![json!({ "role": "user", "content": "bonjour" })],
        }
    }

    fn answer(stop: &str, content: Value) -> String {
        json!({
            "model": OPUS,
            "stop_reason": stop,
            "content": content,
            "usage": { "input_tokens": 100, "output_tokens": 10 }
        })
        .to_string()
    }

    #[test]
    fn builds_the_body_of_a_request() {
        let body = request_body(&request(true));
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["max_tokens"], 16000);
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["system"][0]["type"], "text");
        assert_eq!(body["system"][0]["text"], "consigne");
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["output_config"]["effort"], "high");
        assert_eq!(body["messages"][0]["content"], "bonjour");
        for forbidden in ["temperature", "top_p", "top_k", "thinking", "stream"] {
            assert!(
                body.get(forbidden).is_none(),
                "{forbidden} must not be sent"
            );
        }
    }

    #[test]
    fn adds_the_web_search_only_when_it_is_allowed() {
        let with = request_body(&request(true));
        assert_eq!(with["tools"][0]["type"], "web_search_20260209");
        assert_eq!(with["tools"][0]["name"], "web_search");
        assert_eq!(with["tools"][0]["max_uses"], 8);
        assert_eq!(with["tools"][0]["user_location"]["country"], "FR");
        assert_eq!(
            with["tools"][0]["user_location"]["timezone"],
            "Europe/Paris"
        );
        let without = request_body(&request(false));
        assert!(without.get("tools").is_none());
    }

    #[test]
    fn omits_the_system_block_when_there_is_none() {
        let mut test = request(false);
        test.system = None;
        assert!(request_body(&test).get("system").is_none());
    }

    #[test]
    fn reads_the_text_with_numbered_sources() {
        let response: ApiResponse = serde_json::from_value(json!({
            "model": OPUS,
            "stop_reason": "end_turn",
            "content": [
                { "type": "text", "text": "Le Brent monte." },
                { "type": "server_tool_use", "id": "s1", "name": "web_search",
                  "input": { "query": "brent novembre" } },
                { "type": "web_search_tool_result", "tool_use_id": "s1", "content": [] },
                { "type": "text", "text": " Les stocks baissent.", "citations": [
                    { "type": "web_search_result_location", "url": "https://a.example/1",
                      "title": "Premier", "cited_text": "x" },
                    { "type": "web_search_result_location", "url": "https://b.example/2",
                      "title": "Second" },
                    { "type": "web_search_result_location", "url": "https://a.example/1",
                      "title": "Premier" }
                ] },
                { "type": "unknown_block", "x": 1 }
            ],
            "usage": { "input_tokens": 10, "output_tokens": 5,
                       "server_tool_use": { "web_search_requests": 1 } }
        }))
        .unwrap();
        let (text, sources) = read_text(std::slice::from_ref(&response));
        assert_eq!(text, "Le Brent monte. Les stocks baissent. [1] [2]");
        assert_eq!(
            sources,
            [
                Source {
                    title: "Premier".into(),
                    url: "https://a.example/1".into()
                },
                Source {
                    title: "Second".into(),
                    url: "https://b.example/2".into()
                },
            ]
        );
        assert_eq!(response.usage.web_searches(), 1);
        assert_eq!(response.blocks("server_tool_use").count(), 1);
    }

    #[test]
    fn numbers_the_sources_across_the_answers_without_repeating_them() {
        let first: ApiResponse = serde_json::from_value(json!({
            "content": [{ "type": "text", "text": "A", "citations": [
                { "type": "web_search_result_location", "url": "https://a.example", "title": "A" }] }]
        }))
        .unwrap();
        let second: ApiResponse = serde_json::from_value(json!({
            "content": [{ "type": "text", "text": "B", "citations": [
                { "type": "web_search_result_location", "url": "https://c.example", "title": "C" },
                { "type": "web_search_result_location", "url": "https://a.example", "title": "A" }] }]
        }))
        .unwrap();
        let (text, sources) = read_text(&[first, second]);
        assert_eq!(text, "A [1]B [2] [1]");
        assert_eq!(sources.len(), 2);
    }

    #[test]
    fn estimates_the_cost() {
        let close = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
        assert!(close(cost_usd(OPUS, &usage(1_000_000, 0)), 4.0));
        assert!(close(cost_usd(SONNET, &usage(0, 1_000_000)), 10.0));
        assert_eq!(cost_usd("claude-autre", &usage(10, 10)), None);
        // A dated name of the same model keeps its price.
        assert!(cost_usd("claude-opus-5-5-20261101", &usage(1, 1)).is_some());
        let mixed = Usage {
            input_tokens: Some(1_000_000),
            output_tokens: Some(0),
            cache_creation_input_tokens: Some(1_000_000),
            cache_read_input_tokens: Some(1_000_000),
            server_tool_use: Some(ServerToolUse {
                web_search_requests: Some(3),
            }),
        };
        // 4 * (1 + 1.25 + 0.1) + 3 searches at 0.01
        assert!(close(cost_usd(OPUS, &mixed), 9.43));
        assert_eq!(mixed.input_total(), 3_000_000);
    }

    #[test]
    fn writes_the_messages_of_the_http_errors() {
        let body = |kind: &str, message: &str| {
            json!({ "type": "error", "error": { "type": kind, "message": message } }).to_string()
        };
        let (shown, logged) = failure_messages(401, &body("authentication_error", "invalid"), "k");
        assert_eq!(
            shown,
            "Clé API refusée. Vérifie-la dans les réglages de Claude."
        );
        assert_eq!(logged, "401 authentication_error : invalid");
        assert_eq!(
            failure_messages(403, &body("permission_error", "no"), "k").0,
            "Clé API refusée. Vérifie-la dans les réglages de Claude."
        );
        assert_eq!(
            failure_messages(429, &body("rate_limit_error", "slow"), "k").0,
            "Trop de demandes. Réessaie dans une minute."
        );
        assert_eq!(
            failure_messages(529, &body("overloaded_error", "busy"), "k").0,
            "Le service de Claude est surchargé ou indisponible. Réessaie plus tard."
        );
        assert_eq!(
            failure_messages(500, &body("api_error", "oops"), "k").0,
            "Le service de Claude est surchargé ou indisponible. Réessaie plus tard."
        );
        let (shown, logged) = failure_messages(
            400,
            &body("invalid_request_error", "max_tokens too high"),
            "k",
        );
        assert_eq!(shown, "Claude a refusé la demande : max_tokens too high");
        assert_eq!(logged, "400 invalid_request_error : max_tokens too high");
        assert!(failure_messages(404, "not json", "k")
            .0
            .starts_with("Claude a refusé la demande : "));
    }

    #[test]
    fn hides_the_key_wherever_it_appears() {
        let key = format!("{KEY_PREFIX}fake-secret_123");
        let text = format!("bad key {key} sent, also {KEY_PREFIX}other-One.");
        let hidden = redact(&text, &key);
        assert!(!hidden.to_lowercase().contains(KEY_PREFIX));
        assert!(hidden.contains("[clé masquée]"));
        assert!(hidden.ends_with('.'));
        let body = json!({ "error": { "type": "x", "message": text } }).to_string();
        let (shown, logged) = failure_messages(400, &body, &key);
        assert!(!shown.contains("fake-secret") && !logged.contains("fake-secret"));
    }

    async fn client(replies: Vec<(u16, String)>) -> (Claude, test_support::Mock, Db) {
        let db = Db::open_in_memory().unwrap();
        let errors = ErrorLog::new(db.clone(), || {});
        let mock = test_support::serve(replies).await;
        (Claude::with_url(errors, &mock.url).unwrap(), mock, db)
    }

    #[tokio::test]
    async fn sends_the_headers_and_the_body_of_the_plan() {
        let (claude, mock, _) = client(vec![(
            200,
            answer("end_turn", json!([{ "type": "text", "text": "OK" }])),
        )])
        .await;
        let mut tally = Tally::default();
        let responses = claude
            .complete("cle-de-test", &request(true), &mut tally)
            .await
            .unwrap();
        assert_eq!(read_text(&responses).0, "OK");
        let requests = mock.requests.lock().unwrap();
        let (head, body) = &requests[0];
        let head = head.to_lowercase();
        assert!(head.contains("x-api-key: cle-de-test"));
        assert!(head.contains("anthropic-version: 2026-10-21"));
        assert!(head.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        assert!(head.contains("content-type: application/json"));
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["max_tokens"], 16000);
        assert_eq!(tally.input_tokens, 100);
        assert_eq!(tally.output_tokens, 10);
        assert!(tally.cost_usd().unwrap() > 0.0);
    }

    #[tokio::test]
    async fn continues_a_paused_request_up_to_four_times() {
        let paused = answer("pause_turn", json!([{ "type": "text", "text": "a" }]));
        let (claude, mock, _) = client(vec![
            (200, paused.clone()),
            (200, paused.clone()),
            (
                200,
                answer("end_turn", json!([{ "type": "text", "text": "fin" }])),
            ),
        ])
        .await;
        let mut tally = Tally::default();
        let responses = claude
            .complete("k", &request(false), &mut tally)
            .await
            .unwrap();
        assert_eq!(responses.len(), 3);
        assert_eq!(read_text(&responses).0, "aafin");
        let requests = mock.requests.lock().unwrap();
        let second: Value = serde_json::from_str(&requests[1].1).unwrap();
        // The same request, plus the content received as is, and no message of the user.
        assert_eq!(second["messages"].as_array().unwrap().len(), 2);
        assert_eq!(second["messages"][1]["role"], "assistant");
        assert_eq!(second["messages"][1]["content"][0]["text"], "a");
        let third: Value = serde_json::from_str(&requests[2].1).unwrap();
        assert_eq!(third["messages"].as_array().unwrap().len(), 3);
        assert_eq!(tally.input_tokens, 300);
    }

    #[tokio::test]
    async fn stops_continuing_after_four_pauses() {
        let paused = answer("pause_turn", json!([{ "type": "text", "text": "a" }]));
        let (claude, _, _) = client(vec![(200, paused); 10]).await;
        let mut tally = Tally::default();
        let responses = claude
            .complete("k", &request(false), &mut tally)
            .await
            .unwrap();
        // The first call and four continuations.
        assert_eq!(responses.len(), 5);
    }

    #[tokio::test]
    async fn records_a_failed_call_without_the_key() {
        let key = format!("{KEY_PREFIX}tres-secrete-123");
        let reply = json!({ "type": "error", "error": { "type": "authentication_error",
            "message": format!("invalid x-api-key {key}") } })
        .to_string();
        let (claude, _, db) = client(vec![(401, reply)]).await;
        let mut tally = Tally::default();
        let error = claude
            .complete(&key, &request(false), &mut tally)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), MSG_KEY_REFUSED);
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 10))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, "ANTHROPIC");
        assert_eq!(rows[0].topic, "messages");
        assert!(rows[0].message.starts_with("401 authentication_error : "));
        assert!(!rows[0].message.contains("tres-secrete"));
    }

    #[tokio::test]
    async fn explains_a_refusal_and_an_unreachable_server() {
        let (claude, _, db) = client(vec![(
            200,
            answer("refusal", json!([{ "type": "text", "text": "non" }])),
        )])
        .await;
        let mut tally = Tally::default();
        let error = claude
            .complete("k", &request(false), &mut tally)
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Claude n'a pas pu répondre à cette demande."
        );
        let rows = db
            .call(|conn| repo::app_errors_recent(conn, 10))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);

        // Nothing listens at this address.
        let errors = ErrorLog::new(db.clone(), || {});
        let lost = Claude::with_url(errors, "http://127.0.0.1:9/v1/messages").unwrap();
        let error = lost
            .complete("k", &request(false), &mut Tally::default())
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Impossible de joindre Claude. Vérifie la connexion Internet."
        );
    }

    #[tokio::test]
    async fn records_the_usage_of_a_request() {
        let (_, _, db) = client(vec![]).await;
        let mut tally = Tally::default();
        tally.add(&ApiResponse {
            model: SONNET.to_owned(),
            usage: usage(1_000_000, 1_000_000),
            ..ApiResponse::default()
        });
        tally.record(&db, "BRIEF", 1_000).await;
        // A request that used nothing leaves no line.
        Tally::default().record(&db, "BRIEF", 2_000).await;
        let (cost, count) = db.call(|conn| repo::ai_usage_since(conn, 0)).await.unwrap();
        assert_eq!(count, 1);
        assert!((cost - 12.0).abs() < 1e-9);
        let (_, since) = db
            .call(|conn| repo::ai_usage_since(conn, 5_000))
            .await
            .unwrap();
        assert_eq!(since, 0);
    }

    #[tokio::test]
    async fn reads_the_options_with_their_defaults() {
        let db = Db::open_in_memory().unwrap();
        let read = || db.call(|conn| read_options(conn, Mode::Api));
        // With a subscription, the lighter model while none was chosen.
        let included = db.call(|conn| read_options(conn, Mode::Subscription));
        assert_eq!(included.await.unwrap().model, SONNET);
        assert_eq!(
            read().await.unwrap(),
            Options {
                model: OPUS.into(),
                web_search: true
            }
        );
        db.call(|conn| {
            repo::setting_set(conn, "ai.model", SONNET)?;
            repo::setting_set(conn, "ai.web_search", "0")
        })
        .await
        .unwrap();
        assert_eq!(
            read().await.unwrap(),
            Options {
                model: SONNET.into(),
                web_search: false
            }
        );
        db.call(|conn| repo::setting_set(conn, "ai.model", "autre"))
            .await
            .unwrap();
        assert_eq!(read().await.unwrap().model, OPUS);
    }
}
