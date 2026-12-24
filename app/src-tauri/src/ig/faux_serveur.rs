//! A server that answers like IG, for the tests (PLAN-9 D9): it replays the invented samples of
//! `docs/ig-samples/` on a local port and keeps every request it receives, so that a test can
//! check what was sent. Nothing here leaves the machine.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A request the server received.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    /// The raw query, without the `?`.
    pub query: String,
    /// Header names in lower case.
    pub headers: HashMap<String, String>,
    pub body: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// An answer the server gives.
#[derive(Debug, Clone)]
pub struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    pub fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.to_owned(),
        }
    }

    /// The content of a file of `docs/ig-samples/`.
    pub fn sample(status: u16, file: &str) -> Self {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/ig-samples")
            .join(file);
        let body = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        Self::json(status, &body)
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

struct Route {
    method: String,
    path: String,
    replies: VecDeque<Reply>,
}

#[derive(Default)]
struct Shared {
    routes: Vec<Route>,
    seen: Vec<Seen>,
}

pub struct FauxServeur {
    pub url: String,
    shared: Arc<Mutex<Shared>>,
}

impl FauxServeur {
    /// A server with nothing to say: every route answers 404 until one is added. On the address
    /// given, which is one of this machine's (port 0 for any free one).
    async fn empty_at(address: &str) -> Self {
        let listener = TcpListener::bind(address).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let shared = Arc::new(Mutex::new(Shared::default()));
        let state = Arc::clone(&shared);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    let _ = serve(stream, state).await;
                });
            }
        });
        Self { url, shared }
    }

    /// A server that answers the six calls of Vigie with the samples.
    pub async fn standard() -> Self {
        Self::standard_at("127.0.0.1:0").await
    }

    pub async fn standard_at(address: &str) -> Self {
        let server = Self::empty_at(address).await;
        server.route(
            "POST",
            "/session",
            vec![Reply::sample(200, "session.json")
                .with("CST", "cst-1")
                .with("X-SECURITY-TOKEN", "jeton-1")],
        );
        server.route("PUT", "/session", vec![Reply::json(200, "{}")]);
        server.route(
            "GET",
            "/accounts",
            vec![Reply::sample(200, "accounts.json")],
        );
        // The first account holds the two positions of the sample, the second holds none.
        server.route(
            "GET",
            "/positions",
            vec![
                Reply::sample(200, "positions.json"),
                Reply::json(200, r#"{"positions":[]}"#),
            ],
        );
        server.route(
            "GET",
            "/history/transactions",
            vec![Reply::sample(200, "transactions.json")],
        );
        server.route("GET", "/markets", vec![Reply::sample(200, "markets.json")]);
        for epic in ["XX.D.FICTIF.A.IP", "XX.D.FICTIF.B.CASH"] {
            server.route(
                "GET",
                &format!("/prices/{epic}"),
                vec![Reply::sample(200, "prices.json")],
            );
        }
        server
    }

    /// Sets the answers of a route: each request takes the next, and the last one repeats.
    pub fn route(&self, method: &str, path: &str, replies: Vec<Reply>) {
        let mut shared = self.shared.lock().unwrap();
        shared
            .routes
            .retain(|route| !(route.method == method && route.path == path));
        shared.routes.push(Route {
            method: method.to_owned(),
            path: path.to_owned(),
            replies: replies.into(),
        });
    }

    /// Every request received so far, in order.
    pub fn seen(&self) -> Vec<Seen> {
        self.shared.lock().unwrap().seen.clone()
    }
}

async fn serve(mut stream: TcpStream, shared: Arc<Mutex<Shared>>) -> std::io::Result<()> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            return Ok(());
        }
        data.extend_from_slice(&buffer[..read]);
        if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split(' ');
    let method = request_line.next().unwrap_or("").to_owned();
    let target = request_line.next().unwrap_or("").to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while data.len() < head_end + length {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..read]);
    }
    let body = String::from_utf8_lossy(&data[head_end..]).into_owned();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let reply = {
        let mut shared = shared.lock().unwrap();
        shared.seen.push(Seen {
            method: method.clone(),
            path: path.to_owned(),
            query: query.to_owned(),
            headers,
            body,
        });
        match shared
            .routes
            .iter_mut()
            .find(|route| route.method == method && route.path == path)
        {
            Some(route) if route.replies.len() > 1 => route.replies.pop_front().unwrap(),
            Some(route) => route.replies.front().cloned().unwrap(),
            None => Reply::json(404, r#"{"errorCode":"error.faux.unknown-route"}"#),
        }
    };
    let mut text = format!(
        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        reply.status,
        reply.body.len()
    );
    for (name, value) in &reply.headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(&reply.body);
    stream.write_all(text.as_bytes()).await?;
    stream.shutdown().await
}

/// Not a test: it serves the samples until it is stopped, so that the application can be tried
/// without an account (`VIGIE_IG_URL`, see `docs/ig.md`). It never runs with the others.
#[cfg(test)]
mod trial {
    use super::FauxServeur;

    #[tokio::test]
    #[ignore = "serves until stopped: `cargo test serve_the_fake_ig_for_a_trial -- --ignored --nocapture`"]
    async fn serve_the_fake_ig_for_a_trial() {
        let port = std::env::var("VIGIE_FAUX_PORT").unwrap_or_else(|_| "18765".to_owned());
        let server = FauxServeur::standard_at(&format!("127.0.0.1:{port}")).await;
        println!("FAUX IG : {}", server.url);
        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
    }
}
