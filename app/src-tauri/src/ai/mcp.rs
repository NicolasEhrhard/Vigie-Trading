//! The tools of the assistant, offered to Claude Code over a server of this computer (Model
//! Context Protocol, over HTTP). It lives only during one question, listens on this computer
//! only and answers nobody without the token drawn for that question.

use std::convert::Infallible;
use std::time::Duration;

use chrono::NaiveDate;
use futures_util::stream::{FuturesUnordered, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::ai::tools;
use crate::error::AppError;

/// The name under which Claude Code knows the server.
pub const SERVER_NAME: &str = "vigie";
const PROTOCOL: &str = "2025-11-25";
const PATH: &str = "/mcp";
const HEAD_MAX: usize = 16 * 1024;
const BODY_MAX: usize = 1024 * 1024;
const READ_LIMIT: Duration = Duration::from_secs(30);
const UNKNOWN_METHOD: i64 = -32601;

pub struct Server {
    listener: TcpListener,
    host: String,
    token: String,
}

/// What the tools need to answer.
pub struct Context<'a> {
    pub env: tools::Env<'a>,
    pub today: NaiveDate,
    pub now: i64,
    /// Told what is being read.
    pub emit: &'a (dyn Fn(String) + Sync),
}

fn token() -> Result<String, AppError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| AppError::Invalid("could not draw a random token".into()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

struct Received {
    method: String,
    path: String,
    host: String,
    authorization: String,
    body: Vec<u8>,
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

/// One HTTP request, or `None` when it is cut, too long or unreadable.
async fn read_request(socket: &mut TcpStream) -> Option<Received> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    let head_end = loop {
        if let Some(end) = find_head_end(&bytes) {
            break end;
        }
        let count = socket.read(&mut buffer).await.ok()?;
        if count == 0 || bytes.len() > HEAD_MAX {
            return None;
        }
        bytes.extend_from_slice(&buffer[..count]);
    };
    let head = String::from_utf8(bytes[..head_end].to_vec()).ok()?;
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let (mut host, mut authorization, mut length) = (String::new(), String::new(), 0usize);
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => host = value.to_owned(),
            "authorization" => authorization = value.to_owned(),
            "content-length" => length = value.parse().ok()?,
            _ => {}
        }
    }
    if length > BODY_MAX {
        return None;
    }
    let mut body = bytes[head_end + 4..].to_vec();
    while body.len() < length {
        let count = socket.read(&mut buffer).await.ok()?;
        if count == 0 {
            return None;
        }
        body.extend_from_slice(&buffer[..count]);
    }
    body.truncate(length);
    Some(Received {
        method,
        path,
        host,
        authorization,
        body,
    })
}

async fn write_answer(socket: &mut TcpStream, status: &str, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    // The program that asked is gone: nothing to do.
    let _ = socket.write_all(answer.as_bytes()).await;
    let _ = socket.shutdown().await;
}

/// The tools as the protocol describes them.
fn listed() -> Vec<Value> {
    tools::definitions()
        .into_iter()
        .map(|tool| {
            json!({
                "name": tool["name"],
                "description": tool["description"],
                "inputSchema": tool["input_schema"],
                "annotations": { "readOnlyHint": true }
            })
        })
        .collect()
}

impl Context<'_> {
    /// The answer to one message; `None` for a notification, which expects none.
    async fn answer(&self, message: &Value) -> Option<Value> {
        let id = message.get("id")?.clone();
        let params = &message["params"];
        let result = match message["method"].as_str().unwrap_or("") {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") }
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": listed() })),
            "tools/call" => Ok(self.call(params).await),
            other => Err(format!("unknown method: {other}")),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": UNKNOWN_METHOD, "message": message }
            }),
        })
    }

    async fn call(&self, params: &Value) -> Value {
        let name = params["name"].as_str().unwrap_or("");
        let input = &params["arguments"];
        (self.emit)(tools::step_label(self.env.db, name, input).await);
        tools::prepare(&self.env, name, input).await;
        let (text, is_error) = match tools::run(&self.env, name, input, self.today, self.now).await
        {
            Ok(value) => (value.to_string(), false),
            Err(message) => (message, true),
        };
        json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
    }
}

impl Server {
    pub async fn bind() -> Result<Self, AppError> {
        let unavailable = |error: std::io::Error| {
            AppError::Invalid(format!("could not open the local tools: {}", error.kind()))
        };
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(unavailable)?;
        let host = listener.local_addr().map_err(unavailable)?.to_string();
        Ok(Self {
            listener,
            host,
            token: token()?,
        })
    }

    /// The value of `--mcp-config` of Claude Code.
    pub fn config(&self) -> String {
        json!({ "mcpServers": { SERVER_NAME: {
            "type": "http",
            "url": format!("http://{}{PATH}", self.host),
            "headers": { "Authorization": format!("Bearer {}", self.token) }
        } } })
        .to_string()
    }

    async fn handle(&self, mut socket: TcpStream, context: &Context<'_>) {
        let Ok(Some(request)) = tokio::time::timeout(READ_LIMIT, read_request(&mut socket)).await
        else {
            return;
        };
        // The name of the host is checked too, against a page of a browser that would try to
        // reach this computer.
        if request.host != self.host || request.authorization != format!("Bearer {}", self.token) {
            return write_answer(&mut socket, "401 Unauthorized", "").await;
        }
        if request.path != PATH {
            return write_answer(&mut socket, "404 Not Found", "").await;
        }
        if request.method != "POST" {
            return write_answer(&mut socket, "405 Method Not Allowed", "").await;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&request.body) else {
            return write_answer(&mut socket, "400 Bad Request", "").await;
        };
        match context.answer(&message).await {
            Some(answer) => write_answer(&mut socket, "200 OK", &answer.to_string()).await,
            None => write_answer(&mut socket, "202 Accepted", "").await,
        }
    }

    /// Answers until the future is dropped.
    pub async fn serve(&self, context: &Context<'_>) -> Infallible {
        let mut open = FuturesUnordered::new();
        loop {
            tokio::select! {
                accepted = self.listener.accept() => match accepted {
                    Ok((socket, _)) => open.push(self.handle(socket, context)),
                    // A transient failure of the system: wait, then listen again.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                },
                Some(()) = open.next(), if !open.is_empty() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::ai::context::test_data::{database, day};

    async fn ask(url: &str, token: &str, method: reqwest::Method, body: Value) -> (u16, Value) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let response = reqwest::Client::new()
            .request(method, url)
            .header("authorization", format!("Bearer {token}"))
            .body(body.to_string())
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        let text = response.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn offers_the_tools_to_who_holds_the_token() {
        let (db, market, prices) = database().await;
        let steps = Mutex::new(Vec::new());
        let emit = |label: String| steps.lock().unwrap().push(label);
        let context = Context {
            env: tools::Env {
                db: &db,
                whose: crate::db::repo::Whose::Every,
                market: &market,
                prices: &prices,
            },
            today: day(2026, 11, 3),
            now: 1_796_000_000,
            emit: &emit,
        };
        let server = Server::bind().await.unwrap();
        let config: Value = serde_json::from_str(&server.config()).unwrap();
        let url = config["mcpServers"]["vigie"]["url"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(url.starts_with("http://127.0.0.1:"));
        let token = server.token.clone();
        assert_eq!(token.len(), 64);

        let client = async {
            let post = reqwest::Method::POST;
            let call = |id: i64, method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
            let (status, _) = ask(
                &url,
                "wrong",
                post.clone(),
                call(1, "tools/list", json!({})),
            )
            .await;
            assert_eq!(status, 401);
            let (status, _) = ask(&url, &token, reqwest::Method::GET, json!({})).await;
            assert_eq!(status, 405);

            let (_, answer) = ask(
                &url,
                &token,
                post.clone(),
                call(0, "initialize", json!({ "protocolVersion": "2025-11-25" })),
            )
            .await;
            assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
            let (status, _) = ask(
                &url,
                &token,
                post.clone(),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            )
            .await;
            assert_eq!(status, 202);
            let (_, answer) = ask(
                &url,
                &token,
                post.clone(),
                call(2, "server/discover", json!({})),
            )
            .await;
            assert_eq!(answer["error"]["code"], -32601);

            let (_, answer) =
                ask(&url, &token, post.clone(), call(3, "tools/list", json!({}))).await;
            let listed = answer["result"]["tools"].as_array().unwrap();
            assert_eq!(listed.len(), 7);
            assert_eq!(listed[0]["name"], "get_portfolio_summary");
            assert_eq!(listed[0]["inputSchema"]["type"], "object");

            let (_, answer) = ask(
                &url,
                &token,
                post.clone(),
                call(
                    4,
                    "tools/call",
                    json!({ "name": "get_portfolio_summary",
                                               "arguments": { "scope": "ALL" } }),
                ),
            )
            .await;
            assert_eq!(answer["result"]["isError"], false);
            let text = answer["result"]["content"][0]["text"].as_str().unwrap();
            assert!(text.contains("positions"));

            let (_, answer) = ask(
                &url,
                &token,
                post,
                call(
                    5,
                    "tools/call",
                    json!({ "name": "place_order", "arguments": {} }),
                ),
            )
            .await;
            assert_eq!(answer["result"]["isError"], true);
        };
        tokio::select! {
            () = client => {}
            never = server.serve(&context) => match never {},
        }
        assert_eq!(
            steps.lock().unwrap()[0],
            "A consulté : le résumé de ton portefeuille"
        );
    }
}
