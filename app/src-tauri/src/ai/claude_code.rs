//! The second way to reach Claude: Claude Code, the program of Anthropic installed on this
//! computer and signed in by the user with their own subscription. The application starts it
//! for one request, writes the data on its standard input and reads what it prints.
//!
//! The application never reads, copies or stores the sign-in of Claude Code, and refuses to
//! go on when the program would use something billed by use, such as an API key.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::ai::{redact, Source, Tally, MSG_OVERLOADED, MSG_REFUSAL, MSG_UNREACHABLE};
use crate::error::{AppError, ErrorLog};

/// A web search analysis can take several minutes.
const TIME_LIMIT: Duration = Duration::from_secs(600);
const STATUS_TIME_LIMIT: Duration = Duration::from_secs(30);
/// Waited for what the program complains about, once it ended without a result.
const COMPLAINTS_LIMIT: Duration = Duration::from_secs(5);
/// The screen asks for the status often; the program is not started each time.
const STATUS_KEPT: Duration = Duration::from_secs(60);
/// The result of a tool of the assistant may be long: 200 operations.
const TOOL_OUTPUT_TOKENS: &str = "60000";
const DETAIL_CHARS: usize = 300;
/// Pages listed under a text that cites none.
const SEARCHED_SOURCES: usize = 8;
/// The only variables of Claude that the program inherits: where its settings are, a sign-in
/// of the subscription made for scripts, and where Git Bash is.
const KEPT_VARIABLES: [&str; 3] = [
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_GIT_BASH_PATH",
];
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const MSG_NOT_SIGNED_IN: &str = "Claude Code n'est pas connecté à ton compte. Les réglages de Claude montrent la commande de connexion.";
pub const MSG_PAID_KEY: &str = "Claude Code utiliserait une clé payante au lieu de ton abonnement. La demande a été arrêtée. Les réglages de Claude montrent comment te reconnecter avec ton compte Claude.";
pub const MSG_LIMIT: &str = "Limite de ton abonnement Claude atteinte.";
pub const MSG_MODEL: &str = "Ce modèle n'est pas disponible avec ton abonnement. Choisis-en un autre dans les réglages de Claude.";
pub const MSG_TOO_MANY_STEPS: &str = "Claude n'a pas pu terminer : la demande exige trop d'étapes.";
pub const MSG_NO_ANSWER: &str = "Claude Code n'a pas répondu comme prévu. Mets-le à jour avec la commande « claude update », puis réessaie.";
pub const MSG_TIMEOUT: &str = "Claude n'a pas répondu en 10 minutes. Réessaie.";
pub const MSG_CANNOT_START: &str = "Impossible de lancer Claude Code. Vérifie qu'il est installé.";

/// Error that the screen recognises: the program is not installed.
pub const AI_NO_CODE: &str = "AI_NO_CODE";

/// What the screen learns about the program. Of the account, only the kind of plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeStatus {
    pub installed: bool,
    /// Where the program is, to show the exact command: its folder is not always on the path
    /// of the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Signed in with a subscription of Claude.
    pub signed_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// Signed in, but with something billed by use, which is refused.
    pub paid_key: bool,
}

/// One request.
pub struct Job<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub effort: &'a str,
    pub prompt: &'a str,
    pub web_search: bool,
    /// The shape of the answer, when it is not a text.
    pub schema: Option<&'a Value>,
    /// The configuration of the local server of tools, and the name of that server.
    pub tools: Option<(&'a str, &'a str)>,
    pub max_turns: u32,
}

/// What a request gives back.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub text: String,
    pub structured: Option<Value>,
    /// The pages found by the web searches.
    pub searched: Vec<Source>,
    pub model: String,
    pub truncated: bool,
}

// ---- Where the program is ----

/// The system on which the application runs: the name and the places of Claude Code depend
/// on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Mac,
    Other,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Windows => "claude.exe",
            Self::Mac | Self::Other => "claude",
        }
    }
}

/// The places where Claude Code is installed, best first. Only whole paths are looked at, so
/// that a file of the current folder is never run.
pub fn candidates(
    platform: Platform,
    home: Option<PathBuf>,
    local_data: Option<PathBuf>,
    path: Option<OsString>,
) -> Vec<PathBuf> {
    let name = platform.program();
    let mut found = Vec::new();
    // The installer of Anthropic, on every system.
    if let Some(home) = home {
        found.push(home.join(".local").join("bin").join(name));
    }
    match platform {
        // WinGet.
        Platform::Windows => {
            if let Some(local) = local_data {
                found.push(
                    local
                        .join("Microsoft")
                        .join("WinGet")
                        .join("Links")
                        .join(name),
                );
            }
        }
        // Homebrew, on Apple Silicon and on Intel. A program started from the Finder does not
        // inherit the path of the terminal, so these are not found in `path`.
        Platform::Mac => {
            for folder in ["/opt/homebrew/bin", "/usr/local/bin"] {
                found.push(PathBuf::from(folder).join(name));
            }
        }
        Platform::Other => {}
    }
    if let Some(path) = path {
        found.extend(
            std::env::split_paths(&path)
                .filter(|folder| folder.is_absolute())
                .map(|folder| folder.join(name)),
        );
    }
    found
}

fn locate() -> Option<PathBuf> {
    let platform = Platform::current();
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = match platform {
        Platform::Windows => variable("USERPROFILE"),
        Platform::Mac | Platform::Other => variable("HOME"),
    };
    let local_data = match platform {
        Platform::Windows => variable("LOCALAPPDATA"),
        Platform::Mac | Platform::Other => None,
    };
    candidates(platform, home, local_data, std::env::var_os("PATH"))
        .into_iter()
        .find(|file| file.is_file())
}

/// True for a variable that could send a request elsewhere than to the subscription.
pub fn is_removed(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    (name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE"))
        && !KEPT_VARIABLES.contains(&name.as_str())
}

// ---- What is asked ----

/// The options given to the program. The data of the user is not among them: it goes to the
/// standard input.
pub fn arguments(job: &Job<'_>) -> Vec<String> {
    let built_in = if job.web_search { "WebSearch" } else { "" };
    let mut allowed: Vec<String> = Vec::new();
    if job.web_search {
        allowed.push("WebSearch".to_owned());
    }
    if let Some((_, server)) = job.tools {
        allowed.push(format!("mcp__{server}"));
    }
    let mut list: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--model",
        job.model,
        "--effort",
        job.effort,
        "--system-prompt",
        job.system,
        // Of the built-in tools, at most the web search: nothing that reads or writes files
        // or runs commands.
        "--tools",
        built_in,
        // Neither the settings, the hooks, the plugins nor the instructions of the user.
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-chrome",
        "--no-session-persistence",
        // Anything that is not allowed here is refused without asking.
        "--permission-mode",
        "dontAsk",
        "--max-turns",
    ]
    .iter()
    .map(|text| (*text).to_owned())
    .collect();
    list.push(job.max_turns.to_string());
    if !allowed.is_empty() {
        list.push("--allowedTools".to_owned());
        list.push(allowed.join(","));
    }
    if let Some((config, _)) = job.tools {
        list.push("--mcp-config".to_owned());
        list.push(config.to_owned());
    }
    if let Some(schema) = job.schema {
        list.push("--json-schema".to_owned());
        list.push(schema.to_string());
    }
    list
}

// ---- What is printed ----

/// What was read from the lines printed by the program.
#[derive(Debug, Default)]
pub struct Reading {
    model: String,
    searched: Vec<Source>,
    /// The kind of error of the last message, such as `rate_limit`.
    failure: Option<String>,
    result: Option<Value>,
}

/// What one line asks the caller to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// A web search started.
    Searched(String),
    /// The program announced a source of billing other than the subscription.
    PaidKey,
}

impl Reading {
    /// Reads one line. Lines of an unknown kind are ignored.
    pub fn line(&mut self, line: &str) -> Vec<Step> {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        match value["type"].as_str() {
            Some("system") if value["subtype"] == "init" => {
                let source = value["apiKeySource"].as_str().unwrap_or("none");
                if source != "none" && source != "oauth" {
                    steps.push(Step::PaidKey);
                }
            }
            Some("assistant") => {
                if let Some(error) = value["error"].as_str() {
                    self.failure = Some(error.to_owned());
                }
                let message = &value["message"];
                if let Some(model) = message["model"].as_str() {
                    if !model.starts_with('<') {
                        self.model = model.to_owned();
                    }
                }
                for block in message["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_use" && block["name"] == "WebSearch" {
                        if let Some(query) = block["input"]["query"].as_str() {
                            steps.push(Step::Searched(query.to_owned()));
                        }
                    }
                }
            }
            Some("user") => {
                let results = value["tool_use_result"]["results"].as_array();
                for result in results.into_iter().flatten() {
                    for page in result["content"].as_array().into_iter().flatten() {
                        if let Some(url) = page["url"].as_str() {
                            add_source(&mut self.searched, page["title"].as_str(), url);
                        }
                    }
                }
            }
            Some("result") => self.result = Some(value),
            _ => {}
        }
        steps
    }

    /// Writes what was used in the tally, whether the request succeeded or not.
    fn count(&self, tally: &mut Tally) {
        let Some(result) = &self.result else {
            return;
        };
        // `modelUsage` also counts the calls made to search the web.
        let (mut input, mut output, mut searches) = (0, 0, 0);
        for usage in result["modelUsage"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values())
        {
            let read = |key: &str| usage[key].as_u64().unwrap_or(0);
            input += read("inputTokens")
                + read("cacheReadInputTokens")
                + read("cacheCreationInputTokens");
            output += read("outputTokens");
            searches += read("webSearchRequests");
        }
        tally.add_included(&self.model, input, output, searches);
    }

    /// The answer, or the message for the screen and the line for the journal.
    pub fn finish(self) -> Result<Outcome, (String, String)> {
        let Some(result) = self.result else {
            return Err((MSG_NO_ANSWER.to_owned(), "no result was printed".to_owned()));
        };
        let subtype = result["subtype"].as_str().unwrap_or("");
        if result["is_error"] == true || subtype != "success" {
            let detail = result["result"]
                .as_str()
                .or_else(|| result["errors"][0].as_str())
                .unwrap_or("");
            return Err(failure_messages(
                subtype,
                self.failure.as_deref(),
                result["api_error_status"].as_u64(),
                detail,
            ));
        }
        if result["stop_reason"] == "refusal" {
            return Err((MSG_REFUSAL.to_owned(), "refusal".to_owned()));
        }
        let structured = Some(result["structured_output"].clone()).filter(|value| !value.is_null());
        Ok(Outcome {
            text: result["result"].as_str().unwrap_or("").to_owned(),
            structured,
            searched: self.searched,
            model: self.model,
            truncated: result["stop_reason"] == "max_tokens",
        })
    }
}

/// The message for the screen and the line for the journal of a failed request.
pub fn failure_messages(
    subtype: &str,
    kind: Option<&str>,
    status: Option<u64>,
    detail: &str,
) -> (String, String) {
    let detail: String = redact(detail, "").chars().take(DETAIL_CHARS).collect();
    // Without an answer of the service, the program reports a failure of the connection as
    // one of the service.
    let unreachable = status.is_none()
        && ["Connection", "connect", "timed out"]
            .iter()
            .any(|sign| detail.contains(sign));
    let shown = match (subtype, kind) {
        ("error_max_turns", _) => MSG_TOO_MANY_STEPS.to_owned(),
        ("error_max_structured_output_retries", _) => crate::ai::analysis::NOT_PUBLISHED.to_owned(),
        (_, Some("authentication_failed" | "oauth_org_not_allowed")) => {
            MSG_NOT_SIGNED_IN.to_owned()
        }
        // The program says when the limit starts again.
        (_, Some("rate_limit")) => format!("{MSG_LIMIT} {detail}"),
        (_, Some("model_not_found")) => MSG_MODEL.to_owned(),
        _ if unreachable => MSG_UNREACHABLE.to_owned(),
        (_, Some("server_error")) => MSG_OVERLOADED.to_owned(),
        _ => format!("Claude Code a refusé la demande : {detail}"),
    };
    let status = status.map_or_else(String::new, |status| format!(" {status}"));
    let kind = kind.unwrap_or(subtype);
    (shown, format!("{kind}{status} : {detail}"))
}

// ---- Sources ----

fn add_source(sources: &mut Vec<Source>, title: Option<&str>, url: &str) -> usize {
    if let Some(index) = sources.iter().position(|source| source.url == url) {
        return index + 1;
    }
    sources.push(Source {
        title: title
            .filter(|title| !title.is_empty())
            .unwrap_or(url)
            .to_owned(),
        url: url.to_owned(),
    });
    sources.len()
}

/// Where the address that starts `text` ends: the first parenthesis that closes none of its
/// own.
fn address_end(text: &str) -> Option<usize> {
    let mut open = 0u32;
    for (index, c) in text.char_indices() {
        match c {
            '(' => open += 1,
            ')' if open == 0 => return Some(index),
            ')' => open -= 1,
            c if c.is_whitespace() => return None,
            _ => {}
        }
    }
    None
}

/// The next link `[label](https://…)`: what comes before, the label, the address, the rest.
fn next_link(text: &str) -> Option<(&str, &str, &str, &str)> {
    let mut from = 0;
    loop {
        let middle = from + text[from..].find("](https://")?;
        let open = text[..middle].rfind('[');
        let end = address_end(&text[middle + 2..]).map(|offset| middle + 2 + offset);
        if let (Some(open), Some(end)) = (open, end) {
            let label = &text[open + 1..middle];
            if !label.contains('\n') {
                let url = &text[middle + 2..end];
                return Some((&text[..open], label, url, &text[end + 1..]));
            }
        }
        from = middle + 2;
    }
}

fn starts_sources(line: &str) -> bool {
    let word = line
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '#' | '*' | ':' | '_'))
        .to_lowercase();
    word == "sources" || word == "source"
}

/// Turns the links of a text into the marks ` [n]` that the screen shows, and lists the
/// pages in order of first appearance. A final list of sources is moved to that list. When
/// the text cites nothing, the pages found by the searches are listed.
pub fn cite(text: &str, searched: &[Source]) -> (String, Vec<Source>) {
    let lines: Vec<&str> = text.lines().collect();
    let cut = lines.iter().rposition(|line| starts_sources(line));
    let (body, list) = match cut {
        // Only a list of links may be moved: any other text after the word stays.
        Some(index)
            if lines[index + 1..]
                .iter()
                .all(|line| line.trim().is_empty() || line.contains("https://")) =>
        {
            (lines[..index].join("\n"), lines[index + 1..].join("\n"))
        }
        _ => (text.to_owned(), String::new()),
    };
    let mut sources: Vec<Source> = Vec::new();
    let mut marked = String::new();
    let mut rest = body.as_str();
    while let Some((before, label, url, after)) = next_link(rest) {
        marked.push_str(before);
        let number = add_source(&mut sources, Some(label), url);
        // A label such as « 1 » or « source » says nothing: only the mark is kept.
        if label.chars().all(|c| c.is_ascii_digit()) || starts_sources(label) {
            marked.push_str(&format!("[{number}]"));
        } else {
            marked.push_str(&format!("{label} [{number}]"));
        }
        rest = after;
    }
    marked.push_str(rest);
    let mut rest = list.as_str();
    while let Some((_, label, url, after)) = next_link(rest) {
        add_source(&mut sources, Some(label), url);
        rest = after;
    }
    if sources.is_empty() {
        sources = searched.iter().take(SEARCHED_SOURCES).cloned().collect();
    }
    (marked.trim_end().to_owned(), sources)
}

// ---- The program ----

pub struct ClaudeCode {
    errors: ErrorLog,
    /// An empty folder of the application, so that no file of a project is read.
    work_dir: PathBuf,
    /// For the tests: a given program, variables that point it to a server of this computer,
    /// and the false key that this server needs.
    given: Option<PathBuf>,
    extra: Vec<(String, String)>,
    pub(crate) accept_key: bool,
    status: Mutex<Option<(Instant, CodeStatus)>>,
}

impl ClaudeCode {
    pub fn new(errors: ErrorLog, work_dir: &Path) -> Self {
        Self {
            errors,
            work_dir: work_dir.to_owned(),
            given: None,
            extra: Vec::new(),
            accept_key: false,
            status: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        errors: ErrorLog,
        work_dir: &Path,
        program: PathBuf,
        extra: Vec<(String, String)>,
    ) -> Self {
        Self {
            given: Some(program),
            extra,
            accept_key: true,
            ..Self::new(errors, work_dir)
        }
    }

    fn program(&self) -> Option<PathBuf> {
        self.given.clone().or_else(locate)
    }

    pub fn installed(&self) -> bool {
        self.program().is_some()
    }

    fn command(&self, program: &Path) -> Result<Command, AppError> {
        std::fs::create_dir_all(&self.work_dir).map_err(|error| {
            AppError::Invalid(format!(
                "could not create the folder of Claude Code: {error}"
            ))
        })?;
        let mut command = Command::new(program);
        command.current_dir(&self.work_dir).kill_on_drop(true);
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(is_removed) {
                command.env_remove(name);
            }
        }
        command
            .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
            .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
            .env("ENABLE_TOOL_SEARCH", "false")
            .env("MAX_MCP_OUTPUT_TOKENS", TOOL_OUTPUT_TOKENS)
            .envs(self.extra.iter().map(|(name, value)| (name, value)));
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        Ok(command)
    }

    /// Whether the program is there and signed in. Kept for a minute unless `refresh`.
    pub async fn status(&self, refresh: bool) -> CodeStatus {
        if !refresh {
            let kept = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, status)) = kept.as_ref() {
                if at.elapsed() < STATUS_KEPT {
                    return status.clone();
                }
            }
        }
        let status = self.ask_status().await;
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), status.clone()));
        status
    }

    async fn ask_status(&self) -> CodeStatus {
        let Some(program) = self.program() else {
            return CodeStatus::default();
        };
        let unknown = CodeStatus {
            installed: true,
            program: Some(program.display().to_string()),
            ..CodeStatus::default()
        };
        let Ok(mut command) = self.command(&program) else {
            return unknown;
        };
        command
            .args(["auth", "status"])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        // The answer names the account: it is read here and never written anywhere.
        match tokio::time::timeout(STATUS_TIME_LIMIT, command.output()).await {
            Ok(Ok(output)) => CodeStatus {
                program: unknown.program.clone(),
                ..read_status(&output.stdout)
            },
            _ => {
                tracing::warn!("Claude Code did not give its status");
                unknown
            }
        }
    }

    async fn fail(&self, shown: &str, logged: &str) -> AppError {
        self.errors
            .record_error("ANTHROPIC", "claude-code", logged)
            .await;
        AppError::Invalid(shown.to_owned())
    }

    /// One request. Every failure is recorded in `app_errors`. There is no automatic retry.
    pub async fn run(
        &self,
        job: &Job<'_>,
        tally: &mut Tally,
        on_search: &(dyn Fn(&str) + Sync),
    ) -> Result<Outcome, AppError> {
        let Some(program) = self.program() else {
            return Err(AppError::Invalid(AI_NO_CODE.to_owned()));
        };
        let started = Instant::now();
        let mut command = self.command(&program)?;
        command
            .args(arguments(job))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return Err(self
                    .fail(MSG_CANNOT_START, &format!("start : {}", error.kind()))
                    .await);
            }
        };
        let (Some(mut input), Some(output), Some(mut complaints)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(self.fail(MSG_CANNOT_START, "start : no pipe").await);
        };
        let prompt = job.prompt.to_owned();
        // Written apart, so that a long prompt cannot block the reading.
        let writer = tokio::spawn(async move {
            // A failure shows as a missing result.
            let _ = input.write_all(prompt.as_bytes()).await;
            let _ = input.shutdown().await;
        });
        let errors_text = tokio::spawn(async move {
            let mut text = Vec::new();
            let _ = complaints.read_to_end(&mut text).await;
            String::from_utf8_lossy(&text).into_owned()
        });

        let mut reading = Reading::default();
        // The time limit covers the whole life of the program.
        let followed = async {
            let mut lines = BufReader::new(output);
            let mut line = Vec::new();
            while matches!(lines.read_until(b'\n', &mut line).await, Ok(read) if read > 0) {
                for step in reading.line(&String::from_utf8_lossy(&line)) {
                    match step {
                        Step::Searched(query) => on_search(&query),
                        // Only the tests talk to a server of this computer with a false key.
                        Step::PaidKey if self.accept_key => {}
                        Step::PaidKey => return None,
                    }
                }
                line.clear();
            }
            Some(child.wait().await.ok())
        };
        let finished = tokio::time::timeout(TIME_LIMIT, followed).await;
        let status = match finished {
            Err(_) => {
                let _ = child.start_kill();
                return Err(self.fail(MSG_TIMEOUT, "time limit").await);
            }
            Ok(None) => {
                let _ = child.start_kill();
                return Err(self.fail(MSG_PAID_KEY, "paid key refused").await);
            }
            Ok(Some(status)) => status,
        };
        writer.abort();
        reading.count(tally);
        tracing::info!(
            model = job.model,
            exit = status.and_then(|status| status.code()).unwrap_or(-1),
            milliseconds = started.elapsed().as_millis() as u64,
            "Claude Code ended"
        );
        let printed_result = reading.result.is_some();
        match reading.finish() {
            Ok(outcome) => Ok(outcome),
            Err((shown, mut logged)) => {
                if !printed_result {
                    // An option unknown to an old version, for instance.
                    let text = tokio::time::timeout(COMPLAINTS_LIMIT, errors_text)
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default();
                    if let Some(line) = text.lines().find(|line| !line.trim().is_empty()) {
                        let line: String = redact(line, "").chars().take(DETAIL_CHARS).collect();
                        logged = format!("{logged} : {line}");
                    }
                }
                Err(self.fail(&shown, &logged).await)
            }
        }
    }
}

/// Reads the answer of `claude auth status`.
pub fn read_status(output: &[u8]) -> CodeStatus {
    let value: Value = serde_json::from_slice(output).unwrap_or(Value::Null);
    let logged_in = value["loggedIn"] == true;
    let subscription = matches!(
        value["authMethod"].as_str(),
        Some("claude.ai" | "oauth_token")
    ) && value["apiKeySource"].is_null();
    CodeStatus {
        installed: true,
        program: None,
        signed_in: logged_in && subscription,
        plan: value["subscriptionType"]
            .as_str()
            .filter(|_| logged_in && subscription)
            .map(str::to_owned),
        paid_key: logged_in && !subscription,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn job<'a>(web_search: bool, tools: Option<(&'a str, &'a str)>) -> Job<'a> {
        Job {
            model: "claude-sonnet-5-5",
            system: "Consigne",
            effort: "medium",
            prompt: "DONNEES-PRIVEES",
            web_search,
            schema: None,
            tools,
            max_turns: 7,
        }
    }

    fn after<'a>(list: &'a [String], option: &str) -> Option<&'a str> {
        list.iter()
            .position(|item| item == option)
            .and_then(|index| list.get(index + 1))
            .map(String::as_str)
    }

    #[test]
    fn gives_no_tool_but_the_web_search_and_the_local_ones() {
        let list = arguments(&job(true, Some(("{}", "vigie"))));
        assert_eq!(after(&list, "--tools"), Some("WebSearch"));
        assert_eq!(after(&list, "--allowedTools"), Some("WebSearch,mcp__vigie"));
        assert_eq!(after(&list, "--mcp-config"), Some("{}"));
        assert_eq!(after(&list, "--setting-sources"), Some(""));
        assert_eq!(after(&list, "--permission-mode"), Some("dontAsk"));
        assert_eq!(after(&list, "--max-turns"), Some("7"));
        assert!(list.contains(&"--strict-mcp-config".to_owned()));
        assert!(list.contains(&"--no-session-persistence".to_owned()));
        // This option would ignore the subscription.
        assert!(!list.contains(&"--bare".to_owned()));
        // The data goes to the standard input, never on the command line.
        assert!(!list.iter().any(|item| item.contains("DONNEES-PRIVEES")));

        let list = arguments(&job(false, None));
        assert_eq!(after(&list, "--tools"), Some(""));
        assert_eq!(after(&list, "--allowedTools"), None);
        assert_eq!(after(&list, "--mcp-config"), None);
        assert_eq!(after(&list, "--json-schema"), None);
    }

    #[test]
    fn removes_the_variables_that_would_bill_a_key() {
        for name in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_BASE_URL",
            "anthropic_api_key",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDECODE",
        ] {
            assert!(is_removed(name), "{name}");
        }
        for name in [
            "PATH",
            "USERPROFILE",
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_CODE_OAUTH_TOKEN",
        ] {
            assert!(!is_removed(name), "{name}");
        }
    }

    #[test]
    fn looks_for_the_program_where_each_system_puts_it() {
        let windows = candidates(
            Platform::Windows,
            Some(PathBuf::from("C:\\Users\\a")),
            Some(PathBuf::from("C:\\Users\\a\\AppData\\Local")),
            None,
        );
        assert_eq!(
            windows,
            [
                PathBuf::from("C:\\Users\\a").join(".local/bin/claude.exe"),
                PathBuf::from("C:\\Users\\a\\AppData\\Local")
                    .join("Microsoft/WinGet/Links/claude.exe"),
            ]
        );
        // On a Mac a program started from the Finder has no path of the terminal: the usual
        // places are tried one by one.
        let mac = candidates(Platform::Mac, Some(PathBuf::from("/Users/a")), None, None);
        assert_eq!(
            mac,
            [
                PathBuf::from("/Users/a/.local/bin/claude"),
                PathBuf::from("/opt/homebrew/bin/claude"),
                PathBuf::from("/usr/local/bin/claude"),
            ]
        );
        let other = candidates(Platform::Other, Some(PathBuf::from("/home/a")), None, None);
        assert_eq!(other, [PathBuf::from("/home/a/.local/bin/claude")]);
    }

    #[test]
    fn looks_only_at_whole_paths_of_the_path_variable() {
        let absolute = if cfg!(windows) {
            "C:\\outils"
        } else {
            "/outils"
        };
        let path = std::env::join_paths(["relative", absolute]).unwrap();
        // A platform without fixed folders (the Mac adds those of Homebrew): only the path counts.
        let list = candidates(Platform::Other, None, None, Some(path));
        let name = Platform::Other.program();
        assert_eq!(list, [PathBuf::from(absolute).join(name)]);
    }

    #[test]
    fn accepts_only_a_subscription() {
        let status = |value: Value| read_status(value.to_string().as_bytes());
        let signed = status(json!({ "loggedIn": true, "authMethod": "claude.ai",
                                    "subscriptionType": "pro", "email": "a@b.example" }));
        assert!(signed.signed_in && !signed.paid_key);
        assert_eq!(signed.plan.as_deref(), Some("pro"));
        // Nothing of the account but its plan goes to the screen.
        assert!(!serde_json::to_string(&signed).unwrap().contains("example"));

        let out = status(json!({ "loggedIn": false, "authMethod": "none" }));
        assert!(out.installed && !out.signed_in && !out.paid_key && out.program.is_none());
        let key = status(json!({ "loggedIn": true, "authMethod": "api_key" }));
        assert!(!key.signed_in && key.paid_key);
        let both = status(json!({ "loggedIn": true, "authMethod": "claude.ai",
                                  "apiKeySource": "ANTHROPIC_API_KEY" }));
        assert!(!both.signed_in && both.paid_key);
        assert!(!read_status(b"not json").signed_in);
    }

    fn read(lines: &[Value]) -> (Reading, Vec<Step>) {
        let mut reading = Reading::default();
        let mut steps = Vec::new();
        for line in lines {
            steps.extend(reading.line(&line.to_string()));
        }
        (reading, steps)
    }

    #[test]
    fn reads_a_successful_request() {
        let (reading, steps) = read(&[
            json!({ "type": "system", "subtype": "init", "apiKeySource": "none" }),
            json!({ "type": "assistant", "message": { "model": "claude-sonnet-5-5",
                    "content": [{ "type": "tool_use", "name": "WebSearch",
                                  "input": { "query": "pétrole" } }] } }),
            json!({ "type": "user", "tool_use_result": { "results": [
                    { "content": [{ "title": "Reuters", "url": "https://reuters.example/a" }] },
                    "Texte" ] } }),
            json!({ "type": "result", "subtype": "success", "is_error": false,
                    "result": "Bonjour", "stop_reason": "end_turn",
                    "modelUsage": { "claude-sonnet-5-5": { "inputTokens": 100,
                        "cacheReadInputTokens": 10, "cacheCreationInputTokens": 5,
                        "outputTokens": 40, "webSearchRequests": 1 } } }),
        ]);
        assert_eq!(steps, [Step::Searched("pétrole".to_owned())]);
        let mut tally = Tally::default();
        reading.count(&mut tally);
        assert_eq!(
            (tally.input_tokens, tally.output_tokens, tally.web_searches),
            (115, 40, 1)
        );
        // Included in the subscription: nothing is billed.
        assert_eq!(tally.cost_usd(), Some(0.0));
        let outcome = reading.finish().unwrap();
        assert_eq!(outcome.text, "Bonjour");
        assert_eq!(outcome.model, "claude-sonnet-5-5");
        assert_eq!(outcome.searched.len(), 1);
        assert!(outcome.structured.is_none() && !outcome.truncated);
    }

    #[test]
    fn stops_when_a_key_would_be_billed() {
        let (_, steps) = read(&[json!({ "type": "system", "subtype": "init",
                                        "apiKeySource": "ANTHROPIC_API_KEY" })]);
        assert_eq!(steps, [Step::PaidKey]);
    }

    #[test]
    fn explains_the_failures() {
        let failed = |kind: &str, text: &str| {
            let (reading, _) = read(&[
                json!({ "type": "assistant", "error": kind,
                        "message": { "model": "<synthetic>", "content": [] } }),
                json!({ "type": "result", "subtype": "success", "is_error": true,
                        "result": text }),
            ]);
            reading.finish().unwrap_err().0
        };
        assert_eq!(
            failed("authentication_failed", "Not logged in · Please run /login"),
            MSG_NOT_SIGNED_IN
        );
        assert_eq!(
            failed("rate_limit", "resets 3pm"),
            format!("{MSG_LIMIT} resets 3pm")
        );
        assert_eq!(failed("server_error", "API Error: 529"), MSG_OVERLOADED);
        assert_eq!(
            failed(
                "server_error",
                "API Error: Connection refused (ECONNREFUSED)"
            ),
            MSG_UNREACHABLE
        );
        assert_eq!(failed("model_not_found", "x"), MSG_MODEL);
        assert_eq!(
            failed("unknown", "API Error: Connection error."),
            MSG_UNREACHABLE
        );
        assert!(failed("invalid_request", "Prompt is too long").ends_with("Prompt is too long"));

        let (reading, _) = read(&[json!({ "type": "result", "subtype": "error_max_turns",
            "is_error": true, "errors": ["Reached maximum number of turns (2)"] })]);
        assert_eq!(reading.finish().unwrap_err().0, MSG_TOO_MANY_STEPS);
        assert_eq!(Reading::default().finish().unwrap_err().0, MSG_NO_ANSWER);
    }

    #[test]
    fn never_logs_a_token() {
        let (shown, logged) = failure_messages(
            "success",
            Some("invalid_request"),
            Some(400),
            "bad sk-ant-oat01-abcdef",
        );
        assert!(!shown.contains("abcdef") && !logged.contains("abcdef"));
    }

    fn source(title: &str, url: &str) -> Source {
        Source {
            title: title.to_owned(),
            url: url.to_owned(),
        }
    }

    #[test]
    fn turns_links_into_numbered_sources() {
        let text = "Le pétrole monte ([Reuters](https://r.example/a)). Voir [1](https://b.example) \
                    et [Reuters](https://r.example/a).\n\n**Sources :**\n- [AFP](https://c.example)\n";
        let (marked, sources) = cite(text, &[]);
        assert_eq!(
            marked,
            "Le pétrole monte (Reuters [1]). Voir [2] et Reuters [1]."
        );
        assert_eq!(
            sources,
            [
                source("Reuters", "https://r.example/a"),
                source("1", "https://b.example"),
                source("AFP", "https://c.example"),
            ]
        );
    }

    #[test]
    fn lists_the_searched_pages_when_nothing_is_cited() {
        let searched = [source("Reuters", "https://r.example/a")];
        let (text, sources) = cite("## En bref\nRien de neuf [x] (voir).", &searched);
        assert_eq!(text, "## En bref\nRien de neuf [x] (voir).");
        assert_eq!(sources, searched);
        let (text, sources) = cite("[Page](https://w.example/a_(b)) et la suite.", &[]);
        assert_eq!(text, "Page [1] et la suite.");
        assert_eq!(sources[0].url, "https://w.example/a_(b)");
        // A text after the word « Sources » that is not a list of links stays.
        let (text, _) = cite("Sources\nElles sont rares.", &[]);
        assert_eq!(text, "Sources\nElles sont rares.");
    }
}
