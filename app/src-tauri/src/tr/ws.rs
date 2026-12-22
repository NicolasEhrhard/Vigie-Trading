//! Real time channel: subscriptions, `A`/`D`/`C`/`E` messages and reconnection.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{interval, sleep_until, timeout, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::{COOKIE, USER_AGENT};
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::error::{AppError, ErrorLog};
use crate::state::ConnectionState;
use crate::tr::auth::TrSession;
use crate::tr::delta::apply_delta;
use crate::tr::{WS_PROTOCOL_HISTORY, WS_PROTOCOL_MAIN, WS_URL};

const SOURCE: &str = "TRADE_REPUBLIC";
const CONNECTION_TOPIC: &str = "websocket";
const CONNECT_PAYLOAD: &str = r#"{"locale":"fr","platformId":"webtrading","platformVersion":"chrome - 146.0.0","clientId":"app.traderepublic.com","clientVersion":"5582"}"#;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const PING_INTERVAL: Duration = Duration::from_secs(10);
const SILENCE_LIMIT: Duration = Duration::from_secs(25);
const IDLE_LIMIT: Duration = Duration::from_secs(60);
const RECONNECT_DELAYS_SECS: [u64; 5] = [1, 2, 5, 10, 30];

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Reply = Result<Value, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Always open, reconnects by itself.
    Main,
    /// Opened on demand for price history, closed when unused.
    History,
}

impl Kind {
    fn protocol(self) -> u32 {
        match self {
            Kind::Main => WS_PROTOCOL_MAIN,
            Kind::History => WS_PROTOCOL_HISTORY,
        }
    }
}

enum Command {
    Subscribe {
        key: u64,
        payload: Value,
        replies: mpsc::UnboundedSender<Reply>,
    },
    Unsubscribe {
        key: u64,
    },
    Close,
}

#[derive(Clone)]
pub struct Channel {
    commands: mpsc::UnboundedSender<Command>,
    next_key: Arc<AtomicU64>,
    errors: ErrorLog,
    session: Arc<TrSession>,
    closed: Arc<AtomicBool>,
}

/// Stream of answers to one subscription. Dropping it unsubscribes.
pub struct Subscription {
    key: u64,
    commands: mpsc::UnboundedSender<Command>,
    replies: mpsc::UnboundedReceiver<Reply>,
}

impl Subscription {
    /// `None` once the subscription is over.
    pub async fn next(&mut self) -> Option<Reply> {
        self.replies.recv().await
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // Fails only when the channel is already closed.
        let _ = self.commands.send(Command::Unsubscribe { key: self.key });
    }
}

impl Channel {
    /// Must be called from within the async runtime.
    pub fn open(kind: Kind, session: Arc<TrSession>, errors: ErrorLog) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let closed = Arc::new(AtomicBool::new(false));
        let connection = Connection {
            kind,
            closed: Arc::clone(&closed),
            session: Arc::clone(&session),
            errors: errors.clone(),
            active: BTreeMap::new(),
        };
        tokio::spawn(connection.run(receiver));
        Self {
            commands,
            next_key: Arc::default(),
            errors,
            session,
            closed,
        }
    }

    pub fn subscribe(&self, payload: Value) -> Subscription {
        let key = self.next_key.fetch_add(1, Ordering::Relaxed);
        let (sender, replies) = mpsc::unbounded_channel();
        // On a closed channel the sender is dropped and the stream ends at once.
        let _ = self.commands.send(Command::Subscribe {
            key,
            payload,
            replies: sender,
        });
        Subscription {
            key,
            commands: self.commands.clone(),
            replies,
        }
    }

    pub fn unsubscribe(&self, subscription: Subscription) {
        drop(subscription);
    }

    /// Subscribes, takes the first answer and unsubscribes.
    pub async fn request(&self, payload: Value) -> Reply {
        let topic = topic_of(&payload);
        let mut subscription = self.subscribe(payload);
        match timeout(REQUEST_TIMEOUT, subscription.next()).await {
            Ok(Some(reply)) => reply,
            Ok(None) => Err(AppError::NotConnected),
            Err(_) => {
                let message = "Aucune réponse".to_owned();
                // While the connection is down, silence is expected.
                if self.session.status().state == ConnectionState::Connected {
                    self.errors.record_error(SOURCE, &topic, &message).await;
                }
                Err(AppError::Tr { topic, message })
            }
        }
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.commands.send(Command::Close);
    }
}

struct Active {
    payload: Value,
    replies: mpsc::UnboundedSender<Reply>,
    /// Identifier on the current connection.
    wire_id: Option<u32>,
    previous: String,
}

enum End {
    Closed,
    Idle,
    Lost(String),
}

enum ConnectError {
    NotAuthenticated,
    /// No answer: an outage, said by the connection state.
    Offline(String),
    /// The server answered something unexpected: to be reported.
    Rejected(String),
}

struct Connection {
    kind: Kind,
    /// Closed by its owner: another channel may already speak for the session.
    closed: Arc<AtomicBool>,
    session: Arc<TrSession>,
    errors: ErrorLog,
    active: BTreeMap<u64, Active>,
}

impl Connection {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let mut failures = 0usize;
        loop {
            if self.kind == Kind::History {
                while self.active.is_empty() {
                    let command = commands.recv().await;
                    if !self.apply_offline(command) {
                        return;
                    }
                }
            }

            let failure = match self.connect().await {
                Ok(socket) => {
                    failures = 0;
                    self.report_link(true);
                    match self.serve(socket, &mut commands).await {
                        End::Closed => return,
                        End::Idle => continue,
                        End::Lost(message) => Some(message),
                    }
                }
                Err(ConnectError::NotAuthenticated) => None,
                Err(ConnectError::Offline(message)) => Some(message),
                Err(ConnectError::Rejected(message)) => {
                    self.record(CONNECTION_TOPIC, &message).await;
                    Some(message)
                }
            };
            if let Some(message) = &failure {
                self.report_link(false);
                tracing::warn!(kind = ?self.kind, %message, "channel lost");
            }

            if self.kind == Kind::History {
                // On demand: the callers are told, nothing is retried behind their back.
                for active in std::mem::take(&mut self.active).into_values() {
                    let _ = active.replies.send(Err(AppError::NotConnected));
                }
                continue;
            }

            let seconds = RECONNECT_DELAYS_SECS[failures.min(RECONNECT_DELAYS_SECS.len() - 1)];
            failures += 1;
            let wake = Instant::now() + Duration::from_secs(seconds);
            loop {
                tokio::select! {
                    _ = sleep_until(wake) => break,
                    command = commands.recv() => {
                        if !self.apply_offline(command) {
                            return;
                        }
                    }
                }
            }
        }
    }

    /// Handles a command while there is no connection. Returns `false` to stop.
    fn apply_offline(&mut self, command: Option<Command>) -> bool {
        match command {
            Some(Command::Subscribe {
                key,
                payload,
                replies,
            }) => {
                self.active.insert(
                    key,
                    Active {
                        payload,
                        replies,
                        wire_id: None,
                        previous: String::new(),
                    },
                );
                true
            }
            Some(Command::Unsubscribe { key }) => {
                self.active.remove(&key);
                true
            }
            Some(Command::Close) | None => false,
        }
    }

    fn report_link(&self, up: bool) {
        if self.kind == Kind::Main && !self.closed.load(Ordering::Acquire) {
            self.session.set_link_up(up);
        }
    }

    async fn connect(&self) -> Result<Socket, ConnectError> {
        if !self.session.is_authenticated() {
            return Err(ConnectError::NotAuthenticated);
        }
        self.session.ensure_fresh().await.map_err(|error| {
            ConnectError::Offline(format!("session refresh failed: {}", error.code()))
        })?;
        let profile = self.session.profile().await.map_err(failed)?;

        let mut request = WS_URL.into_client_request().map_err(failed)?;
        let user_agent = HeaderValue::from_str(&profile.user_agent).map_err(failed)?;
        let mut cookie = HeaderValue::from_str(&self.session.cookie_header())
            .map_err(|_| ConnectError::Rejected("invalid cookie header".into()))?;
        cookie.set_sensitive(true);
        request.headers_mut().insert(USER_AGENT, user_agent);
        request.headers_mut().insert(COOKIE, cookie);

        let handshake = async {
            let (mut socket, _) = connect_async(request).await.map_err(connection_failed)?;
            let hello = format!("connect {} {CONNECT_PAYLOAD}", self.kind.protocol());
            socket
                .send(Message::text(hello))
                .await
                .map_err(connection_failed)?;
            match socket.next().await {
                Some(Ok(Message::Text(text))) if text.as_str() == "connected" => Ok(socket),
                Some(Ok(reply)) => {
                    Err(ConnectError::Rejected(format!("unexpected reply: {reply}")))
                }
                Some(Err(error)) => Err(connection_failed(error)),
                None => Err(ConnectError::Offline("connection closed".into())),
            }
        };
        timeout(CONNECT_TIMEOUT, handshake)
            .await
            .map_err(|_| ConnectError::Offline("connection timed out".into()))?
    }

    async fn serve(
        &mut self,
        mut socket: Socket,
        commands: &mut mpsc::UnboundedReceiver<Command>,
    ) -> End {
        // Identifiers are increasing integers starting at 1 on each connection.
        let mut next_id = 1u32;
        for active in self.active.values_mut() {
            active.wire_id = Some(next_id);
            active.previous.clear();
            let message = format!("sub {next_id} {}", active.payload);
            if let Err(error) = socket.send(Message::text(message)).await {
                return End::Lost(error.to_string());
            }
            next_id += 1;
        }

        let mut ping = interval(PING_INTERVAL);
        let mut last_received = Instant::now();
        let mut idle_since = Instant::now();
        loop {
            let idle = self.kind == Kind::History && self.active.is_empty();
            if !self.active.is_empty() {
                idle_since = Instant::now();
            }
            tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Subscribe { key, payload, replies }) => {
                        let message = format!("sub {next_id} {payload}");
                        self.active.insert(key, Active {
                            payload,
                            replies,
                            wire_id: Some(next_id),
                            previous: String::new(),
                        });
                        next_id += 1;
                        if let Err(error) = socket.send(Message::text(message)).await {
                            return End::Lost(error.to_string());
                        }
                    }
                    Some(Command::Unsubscribe { key }) => {
                        if let Some(id) = self.active.remove(&key).and_then(|active| active.wire_id) {
                            if let Err(error) = socket.send(Message::text(format!("unsub {id}"))).await {
                                return End::Lost(error.to_string());
                            }
                            idle_since = Instant::now();
                        }
                    }
                    Some(Command::Close) | None => {
                        // The connection is being dropped either way.
                        let _ = socket.close(None).await;
                        return End::Closed;
                    }
                },
                message = socket.next() => {
                    let message = match message {
                        Some(Ok(message)) => message,
                        Some(Err(error)) => return End::Lost(error.to_string()),
                        None => return End::Lost("connection closed".into()),
                    };
                    last_received = Instant::now();
                    match message {
                        Message::Text(text) => {
                            if let Some(id) = self.receive(text.as_str()).await {
                                if let Err(error) = socket.send(Message::text(format!("unsub {id}"))).await {
                                    return End::Lost(error.to_string());
                                }
                            }
                        }
                        Message::Close(_) => return End::Lost("closed by the server".into()),
                        _ => {}
                    }
                },
                _ = ping.tick() => {
                    // Without this a dead network connection can go unnoticed for a long time.
                    if last_received.elapsed() > SILENCE_LIMIT {
                        return End::Lost("no answer from the server".into());
                    }
                    if let Err(error) = socket.send(Message::Ping(Default::default())).await {
                        return End::Lost(error.to_string());
                    }
                },
                _ = sleep_until(idle_since + IDLE_LIMIT), if idle => {
                    let _ = socket.close(None).await;
                    return End::Idle;
                },
            }
        }
    }

    /// Handles one message. Returns the identifier to unsubscribe, if any.
    async fn receive(&mut self, text: &str) -> Option<u32> {
        let (id, code, content) = parse_message(text)?;
        let key = self
            .active
            .iter()
            .find(|(_, active)| active.wire_id == Some(id))
            .map(|(key, _)| *key)?;
        let active = self.active.get_mut(&key)?;
        let answer = match code {
            'A' => Ok(content.to_owned()),
            'D' => apply_delta(&active.previous, content).map_err(|error| error.to_string()),
            'C' => {
                self.active.remove(&key);
                return None;
            }
            'E' => Err(content.to_owned()),
            _ => return None,
        };
        let parsed = answer.and_then(|body| {
            let value = if body.is_empty() {
                Ok(Value::Object(Default::default()))
            } else {
                serde_json::from_str(&body)
                    .map_err(|error| format!("Réponse JSON illisible : {error}"))
            };
            active.previous = body;
            value
        });
        match parsed {
            Ok(value) => {
                // A dropped receiver sends its own `Unsubscribe`.
                let _ = active.replies.send(Ok(value));
                None
            }
            Err(message) => {
                let topic = topic_of(&active.payload);
                let _ = active.replies.send(Err(AppError::Tr {
                    topic: topic.clone(),
                    message: message.clone(),
                }));
                self.active.remove(&key);
                self.record(&topic, &message).await;
                Some(id)
            }
        }
    }

    async fn record(&self, topic: &str, message: &str) {
        self.errors.record_error(SOURCE, topic, message).await;
    }
}

/// A request that could not even be built.
fn failed(error: impl std::fmt::Display) -> ConnectError {
    ConnectError::Rejected(error.to_string())
}

fn connection_failed(error: tungstenite::Error) -> ConnectError {
    match error {
        tungstenite::Error::Http(_) => ConnectError::Rejected(error.to_string()),
        _ => ConnectError::Offline(error.to_string()),
    }
}

fn topic_of(payload: &Value) -> String {
    payload["type"]
        .as_str()
        .unwrap_or(CONNECTION_TOPIC)
        .to_owned()
}

/// Splits `<id> <code> <content>`.
fn parse_message(text: &str) -> Option<(u32, char, &str)> {
    let (id, rest) = text.split_once(' ')?;
    let mut characters = rest.chars();
    let code = characters.next()?;
    Some((id.parse().ok()?, code, characters.as_str().trim_start()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_messages() {
        assert_eq!(
            parse_message(r#"12 A {"a": 1}"#),
            Some((12, 'A', r#"{"a": 1}"#))
        );
        assert_eq!(parse_message("3 D =5\t-1"), Some((3, 'D', "=5\t-1")));
        assert_eq!(parse_message("4 C"), Some((4, 'C', "")));
        assert_eq!(parse_message("connected"), None);
    }
}
