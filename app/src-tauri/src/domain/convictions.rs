//! « Ma conviction » (PLAN-5 § 5.7): what a measurable check observes in the published
//! figures. It never changes what the user validated.

use chrono::NaiveDate;
use serde::Serialize;

use crate::domain::expectations::PeriodKind;

/// One published figure of a period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Published {
    pub period_end: NaiveDate,
    pub kind: PeriodKind,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum State {
    Confirmed,
    Watch,
    Contradicted,
    Insufficient,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observed {
    pub state: State,
    /// The periods looked at, the latest first.
    pub values: Vec<(NaiveDate, f64)>,
}

/// What contradicts the check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub threshold: f64,
    /// Contradicted under the threshold, else over it.
    pub below: bool,
    /// Comparable periods in a row it takes.
    pub periods: usize,
}

/// Whether two period ends follow each other.
fn follow(earlier: NaiveDate, later: NaiveDate, kind: PeriodKind) -> bool {
    let days = (later - earlier).num_days();
    match kind {
        PeriodKind::Quarter => (80..=100).contains(&days),
        PeriodKind::Half => (170..=195).contains(&days),
        PeriodKind::Year => (355..=375).contains(&days),
    }
}

/// The last `periods` published in a row. Contradicted when all of them break the threshold,
/// to watch when the latest does, insufficient when a period is missing.
pub fn observe(rule: Rule, published: &[Published]) -> Observed {
    let mut sorted: Vec<Published> = published.to_vec();
    sorted.sort_by_key(|one| std::cmp::Reverse(one.period_end));
    let mut taken: Vec<Published> = Vec::new();
    for one in sorted {
        match taken.last() {
            None => taken.push(one),
            Some(last)
                if one.kind == last.kind && follow(one.period_end, last.period_end, one.kind) =>
            {
                taken.push(one);
            }
            // Another length of period, or the same period again: not this series.
            Some(last) if one.kind != last.kind || one.period_end == last.period_end => {}
            Some(_) => break,
        }
        if taken.len() == rule.periods {
            break;
        }
    }
    let breaks = |value: f64| {
        if rule.below {
            value < rule.threshold
        } else {
            value > rule.threshold
        }
    };
    let state = match taken.first() {
        None => State::Insufficient,
        Some(latest) if !breaks(latest.value) => State::Confirmed,
        // The latest breaks it: how many in a row decides.
        Some(_) if taken.iter().any(|one| !breaks(one.value)) => State::Watch,
        Some(_) if taken.len() < rule.periods => State::Insufficient,
        Some(_) => State::Contradicted,
    };
    Observed {
        state,
        values: taken
            .iter()
            .map(|one| (one.period_end, one.value))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quarter(end: &str, value: f64) -> Published {
        Published {
            period_end: end.parse().unwrap(),
            kind: PeriodKind::Quarter,
            value,
        }
    }

    /// « Operating margin under 15 % during two comparable quarters ».
    const RULE: Rule = Rule {
        threshold: 15.0,
        below: true,
        periods: 2,
    };

    #[test]
    fn needs_two_quarters_in_a_row_to_contradict() {
        let state = |published: &[Published]| observe(RULE, published).state;
        assert_eq!(state(&[]), State::Insufficient);
        assert_eq!(
            state(&[quarter("2026-06-30", 14.0), quarter("2026-09-30", 16.0)]),
            State::Confirmed
        );
        assert_eq!(
            state(&[quarter("2026-06-30", 18.0), quarter("2026-09-30", 14.0)]),
            State::Watch
        );
        assert_eq!(
            state(&[quarter("2026-06-30", 14.5), quarter("2026-09-30", 14.0)]),
            State::Contradicted
        );
        // June is missing: March cannot make two in a row.
        let gapped = observe(
            RULE,
            &[quarter("2026-03-31", 10.0), quarter("2026-09-30", 14.0)],
        );
        assert_eq!(gapped.state, State::Insufficient);
        assert_eq!(gapped.values.len(), 1);
        // A yearly figure in between is not a quarter.
        let mut mixed = vec![quarter("2026-06-30", 14.0), quarter("2026-09-30", 14.0)];
        mixed.push(Published {
            period_end: "2026-08-31".parse().unwrap(),
            kind: PeriodKind::Year,
            value: 30.0,
        });
        assert_eq!(state(&mixed), State::Contradicted);
    }
}
