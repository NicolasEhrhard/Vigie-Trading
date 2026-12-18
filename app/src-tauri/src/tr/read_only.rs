//! Guardrail: Vigie only reads (PLAN-7 lot 87). The topics of the real time link and the paths
//! of the web interface that `tr/` uses are compared to the list written in
//! `docs/connecteurs.md`. A new one fails the test until it is added there, with its reason.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn manifest(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// The non-test source of every file of `tr/`.
fn sources() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(manifest("src/tr")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap().to_owned();
            files.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                code,
            ));
        }
    }
    files
}

/// The string literals of a line, without the escaped ones (none matters here).
fn literals(line: &str) -> Vec<&str> {
    line.split('"').skip(1).step_by(2).collect()
}

/// What `tr/` can send: `(topics, paths, POST count)`.
fn used() -> (BTreeSet<String>, BTreeSet<String>, usize) {
    let mut topics = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut posts = 0;
    let files = sources();
    let export_path = files
        .iter()
        .flat_map(|(_, code)| code.lines())
        .find(|line| line.trim_start().starts_with("const EXPORT_PATH"))
        .and_then(|line| literals(line).first().map(|path| (*path).to_owned()))
        .expect("the export path is a constant of tr/topics.rs");
    for (_, code) in &files {
        for line in code.lines() {
            let text = line.trim_start();
            if text.starts_with("//") || text.starts_with("const ") {
                continue;
            }
            posts += line.matches("Method::POST").count();
            for method in ["PUT", "DELETE", "PATCH"] {
                assert!(
                    !line.contains(&format!("Method::{method}")),
                    "a write method in tr/: {line}"
                );
            }
            if let Some(start) = line.find("\"type\": \"") {
                let rest = &line[start + "\"type\": \"".len()..];
                topics.insert(rest.split('"').next().unwrap().to_owned());
            }
            for literal in literals(line) {
                let path = if literal.starts_with("/api/") {
                    literal.to_owned()
                } else if let Some(suffix) = literal.strip_prefix("{EXPORT_PATH}") {
                    format!("{export_path}{suffix}")
                } else if literal.starts_with("{}/") {
                    literal.to_owned()
                } else {
                    continue;
                };
                paths.insert(path.split('?').next().unwrap().to_owned());
            }
        }
    }
    (topics, paths, posts)
}

struct Allowed {
    topics: BTreeSet<String>,
    writes: BTreeSet<String>,
    paths: BTreeSet<String>,
    posts: usize,
}

/// The table between the two markers of `docs/connecteurs.md`: `| kind | value | access | why |`.
fn allowed() -> Allowed {
    let text = std::fs::read_to_string(manifest("../docs/connecteurs.md")).unwrap();
    let begin = "<!-- liste-autorisee:debut -->";
    let end = "<!-- liste-autorisee:fin -->";
    let table = text
        .split(begin)
        .nth(1)
        .and_then(|rest| rest.split(end).next())
        .expect("the list is between its two markers in docs/connecteurs.md");
    let mut allowed = Allowed {
        topics: BTreeSet::new(),
        writes: BTreeSet::new(),
        paths: BTreeSet::new(),
        posts: 0,
    };
    for line in table.lines().filter(|line| line.starts_with('|')) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // The first cell is empty (before the first bar).
        let (kind, value, access) = (cells[1], cells[2].trim_matches('`'), cells[3]);
        let reason = cells.get(4).copied().unwrap_or("");
        match kind {
            "ws" | "http" => assert!(!reason.is_empty(), "no reason given for {value}"),
            _ => continue,
        }
        assert!(
            matches!(access, "lecture" | "écriture" | "POST"),
            "unknown access `{access}` for {value}"
        );
        match kind {
            "ws" => {
                allowed.topics.insert(value.to_owned());
                if access == "écriture" {
                    allowed.writes.insert(value.to_owned());
                }
            }
            _ => {
                allowed.paths.insert(value.to_owned());
                allowed.posts += usize::from(access == "POST");
            }
        }
    }
    allowed
}

#[test]
fn every_topic_and_path_used_is_on_the_list_and_every_one_on_the_list_is_used() {
    let (topics, paths, _) = used();
    let allowed = allowed();
    let unlisted: Vec<_> = topics.difference(&allowed.topics).collect();
    assert!(
        unlisted.is_empty(),
        "topics sent to Trade Republic and not on the list of docs/connecteurs.md: {unlisted:?}"
    );
    let unused: Vec<_> = allowed.topics.difference(&topics).collect();
    assert!(
        unused.is_empty(),
        "topics listed and no longer used: {unused:?}"
    );
    let unlisted: Vec<_> = paths.difference(&allowed.paths).collect();
    assert!(
        unlisted.is_empty(),
        "paths called and not on the list of docs/connecteurs.md: {unlisted:?}"
    );
    let unused: Vec<_> = allowed.paths.difference(&paths).collect();
    assert!(
        unused.is_empty(),
        "paths listed and no longer used: {unused:?}"
    );
}

#[test]
fn the_only_writes_are_the_two_of_the_watch_list() {
    assert_eq!(
        allowed().writes,
        BTreeSet::from([
            "addToWatchlist".to_owned(),
            "removeFromWatchlist".to_owned()
        ])
    );
}

#[test]
fn the_only_posts_are_the_login_its_code_and_the_request_of_the_export() {
    let (_, _, posts) = used();
    // Each is a request that asks for something to be read, none changes the account.
    assert_eq!(posts, allowed().posts);
    assert_eq!(posts, 3);
}

#[test]
fn nothing_outside_tr_talks_to_trade_republic() {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(&manifest("src"), &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap();
        let inside_tr = file.starts_with(manifest("src/tr"));
        for line in code
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            if !inside_tr {
                assert!(
                    !line.contains("api.traderepublic.com"),
                    "{} names the host of Trade Republic: {line}",
                    file.display()
                );
            }
        }
    }
}
