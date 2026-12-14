//! « Depuis ta dernière visite » (PLAN-5 § 5.10): at most five dated facts, by a fixed order of
//! kinds. No score: what was already acknowledged does not come back unless it changed.

use std::collections::HashSet;

use chrono::NaiveDate;
use serde::Serialize;

pub const SHOWN: usize = 5;

/// The order is the priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Kind {
    Contradicted,
    Publication,
    Exposure,
    Macro,
    Deadline,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// Changes when the event does: what makes it shown once.
    pub key: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<NaiveDate>,
    pub title: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isin: Option<String>,
    /// Tells what the user wrote: hidden in discreet mode.
    pub private: bool,
}

/// The items not yet acknowledged, the first `SHOWN` by priority, and how many wait.
pub fn select(mut candidates: Vec<Item>, seen: &HashSet<String>) -> (Vec<Item>, usize) {
    candidates.retain(|item| !seen.contains(&item.key));
    // The latest fact first; the nearest deadline first.
    candidates.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| match a.kind {
                Kind::Deadline => a.day.cmp(&b.day),
                _ => b.day.cmp(&a.day),
            })
            .then_with(|| a.key.cmp(&b.key))
    });
    candidates.dedup_by(|a, b| a.key == b.key);
    let waiting = candidates.len().saturating_sub(SHOWN);
    candidates.truncate(SHOWN);
    (candidates, waiting)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str, kind: Kind, day: &str) -> Item {
        Item {
            key: key.into(),
            kind,
            day: Some(day.parse().unwrap()),
            title: key.into(),
            source: "démonstration".into(),
            isin: None,
            private: false,
        }
    }

    #[test]
    fn shows_five_by_priority_and_never_again_what_was_read() {
        let all = vec![
            item("far", Kind::Deadline, "2026-12-20"),
            item("near", Kind::Deadline, "2026-12-15"),
            item("old", Kind::Publication, "2026-11-01"),
            item("new", Kind::Publication, "2026-12-01"),
            item("broken", Kind::Contradicted, "2026-09-30"),
            item("macro", Kind::Macro, "2026-12-01"),
            item("expo", Kind::Exposure, "2026-12-02"),
        ];
        let (shown, waiting) = select(all.clone(), &HashSet::new());
        let keys: Vec<&str> = shown.iter().map(|one| one.key.as_str()).collect();
        assert_eq!(keys, ["broken", "new", "old", "expo", "macro"]);
        assert_eq!(waiting, 2);
        // Once read, the rest comes up and nothing returns.
        let seen: HashSet<String> = shown.iter().map(|one| one.key.clone()).collect();
        let (next, waiting) = select(all.clone(), &seen);
        let keys: Vec<&str> = next.iter().map(|one| one.key.as_str()).collect();
        assert_eq!((keys, waiting), (vec!["near", "far"], 0));
    }
}
