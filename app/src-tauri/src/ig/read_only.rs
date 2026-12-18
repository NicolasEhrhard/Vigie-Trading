//! Guardrail: Vigie only reads at IG (PLAN-9 § 0.4). What `ig/` can send is compared to the list
//! written in `docs/connecteurs.md`. A new call fails the test until it is added there, with its
//! reason.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::Call;

fn manifest(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// The non-test source of a file: everything before its `#[cfg(test)]` module of tests.
fn code(path: &str) -> String {
    let text = std::fs::read_to_string(manifest(path)).unwrap();
    // The tests are the last item of the file; an earlier `#[cfg(test)]` marks a module only.
    let end = text.rfind("#[cfg(test)]").unwrap_or(text.len());
    text[..end].to_owned()
}

/// `(method, path, version, access)` of each line of the table of IG in `docs/connecteurs.md`.
fn allowed() -> Vec<(String, String, String, String)> {
    let text = std::fs::read_to_string(manifest("../docs/connecteurs.md")).unwrap();
    let table = text
        .split("<!-- liste-autorisee-ig:debut -->")
        .nth(1)
        .and_then(|rest| rest.split("<!-- liste-autorisee-ig:fin -->").next())
        .expect("the list of IG is between its two markers in docs/connecteurs.md");
    let mut rows = Vec::new();
    for line in table.lines().filter(|line| line.starts_with('|')) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let (method, path, version, access) =
            (cells[1], cells[2].trim_matches('`'), cells[3], cells[4]);
        if method == "Méthode" || method.starts_with('-') {
            continue;
        }
        assert!(
            !cells.get(5).copied().unwrap_or("").is_empty(),
            "no reason given for {method} {path}"
        );
        rows.push((
            method.to_owned(),
            path.to_owned(),
            version.to_owned(),
            access.to_owned(),
        ));
    }
    rows
}

#[test]
fn what_ig_can_be_sent_is_exactly_the_list_of_the_documentation() {
    let sent: BTreeSet<(String, String, String)> = Call::ALL
        .iter()
        .map(|call| {
            (
                call.method().to_string(),
                call.path().to_owned(),
                call.version().to_owned(),
            )
        })
        .collect();
    let listed: BTreeSet<(String, String, String)> = allowed()
        .into_iter()
        .map(|(method, path, version, _)| (method, path, version))
        .collect();
    assert_eq!(sent, listed, "ig::Call and docs/connecteurs.md disagree");
}

#[test]
fn only_a_get_reads_and_only_the_session_is_written() {
    for (method, path, _, access) in allowed() {
        match method.as_str() {
            "GET" => assert_eq!(access, "lecture", "{path}"),
            "POST" | "PUT" => {
                assert_eq!(access, "session", "{method} {path}");
                assert_eq!(
                    path, "/session",
                    "a write other than the session: {method} {path}"
                );
            }
            other => panic!("method {other} is not allowed: {path}"),
        }
    }
    // The negotiation paths of IG are never named.
    let source = code("src/ig/mod.rs");
    for forbidden in [
        "/positions/otc",
        "/workingorders",
        "/confirms",
        "/operations",
    ] {
        assert!(!source.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn the_code_sends_only_through_the_table() {
    let source = code("src/ig/mod.rs");
    let lines: Vec<&str> = source
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .collect();
    let count = |pattern: &str| lines.iter().filter(|line| line.contains(pattern)).count();
    // One place sends, and it takes the method from `Call`.
    assert_eq!(count(".request("), 1);
    let compact: String = lines.concat().split_whitespace().collect();
    assert_eq!(compact.matches(".request(call.method(),").count(), 1);
    // The shortcuts of the HTTP client, and the other methods, are never used.
    for shortcut in [
        ".post(", ".put(", ".delete(", ".patch(", ".head(", ".get(\"",
    ] {
        assert_eq!(count(shortcut), 0, "{shortcut}");
    }
    // The methods appear only in the table of `Call`.
    assert_eq!(count("Method::POST"), 1);
    assert_eq!(count("Method::PUT"), 1);
    assert_eq!(count("Method::GET"), 1);
    for other in [
        "Method::DELETE",
        "Method::PATCH",
        "Method::HEAD",
        "Method::OPTIONS",
    ] {
        assert_eq!(count(other), 0, "{other}");
    }
    // The paths too: each of the table once, and none anywhere else.
    let paths: BTreeSet<&str> = Call::ALL.iter().map(|call| call.path()).collect();
    let literals = lines
        .iter()
        .filter(|line| line.contains("=>") && line.contains('"'))
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter(|literal| literal.starts_with('/'))
        .count();
    assert_eq!(literals, Call::ALL.len() - 1, "{paths:?}");
}

#[test]
fn the_connector_and_the_models_send_nothing() {
    for file in ["src/ig/models.rs", "src/broker/ig.rs"] {
        let path = manifest(file);
        if !path.exists() {
            continue;
        }
        let source = code(file);
        for word in ["reqwest", "TcpStream", "Method::"] {
            assert!(!source.contains(word), "{file} uses {word}");
        }
    }
}
