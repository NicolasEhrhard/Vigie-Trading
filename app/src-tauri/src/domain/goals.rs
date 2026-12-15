//! Goals (PLAN-6 § 5.2): an amount at a date, three yearly rates chosen by the user, and the
//! comparison of what was planned with what happened. A projection, never a forecast.

use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::domain::projection::{deflate, grow, monthly_rate, needed_monthly, reach_month};

/// At most this many active goals.
pub const MAX_ACTIVE: usize = 20;
/// The reach date is looked for this far ahead, in months.
const REACH_LIMIT: u32 = 60 * 12;
pub const MIN_RATE: f64 = -20.0;
pub const MAX_RATE: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Origin {
    Manual,
    PortfolioIrr,
    PassiveRef,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Manual => "MANUAL",
            Origin::PortfolioIrr => "PORTFOLIO_IRR",
            Origin::PassiveRef => "PASSIVE_REF",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "PORTFOLIO_IRR" => Origin::PortfolioIrr,
            "PASSIVE_REF" => Origin::PassiveRef,
            _ => Origin::Manual,
        }
    }
}

/// What the user types; rates in percent per year.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub name: String,
    pub scope: String,
    pub target: f64,
    pub target_day: NaiveDate,
    pub monthly: f64,
    pub low: f64,
    pub mid: f64,
    pub high: f64,
    pub inflation: f64,
    pub mid_origin: Origin,
    pub mid_period: Option<String>,
}

/// One saved set of hypotheses, applied from `from_day`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub revision: u32,
    pub created_at: i64,
    pub from_day: NaiveDate,
    pub monthly: f64,
    pub low: f64,
    pub mid: f64,
    pub high: f64,
    pub inflation: f64,
    pub mid_origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mid_period: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: i64,
    pub name: String,
    pub scope: String,
    pub target: f64,
    pub target_day: NaiveDate,
    pub archived: bool,
    pub created_at: i64,
    pub start_day: NaiveDate,
    pub start_value: f64,
    /// Money put in the scope up to the start, as the Bilan counts it.
    pub start_invested: f64,
    /// Oldest first; never empty.
    pub revisions: Vec<Revision>,
}

impl Goal {
    pub fn current(&self) -> &Revision {
        self.revisions
            .last()
            .expect("un objectif a toujours une révision")
    }
}

/// Checks what is typed; the message is shown as is.
pub fn validate(input: &Input, today: NaiveDate) -> Result<(), String> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("Le nom doit compter de 1 à 80 caractères.".into());
    }
    let finite = [
        input.target,
        input.monthly,
        input.low,
        input.mid,
        input.high,
        input.inflation,
    ];
    if finite.iter().any(|value| !value.is_finite()) {
        return Err("Un nombre n'est pas lisible.".into());
    }
    if input.target <= 0.0 {
        return Err("Le montant cible doit être positif.".into());
    }
    if input.target_day <= today {
        return Err("La date cible doit être après aujourd'hui.".into());
    }
    if input.monthly < 0.0 {
        return Err("Le versement mensuel ne peut pas être négatif.".into());
    }
    for rate in [input.low, input.mid, input.high] {
        if !(MIN_RATE..=MAX_RATE).contains(&rate) {
            return Err(format!(
                "Un taux doit rester entre {MIN_RATE} % et {MAX_RATE} % par an."
            ));
        }
    }
    if !(input.low <= input.mid && input.mid <= input.high) {
        return Err("Les taux doivent aller du prudent au favorable.".into());
    }
    if !(0.0..=20.0).contains(&input.inflation) {
        return Err("L'inflation doit rester entre 0 % et 20 %.".into());
    }
    Ok(())
}

/// Whole months from `from` to `to`; 0 when `to` is not after `from`.
pub fn months_between(from: NaiveDate, to: NaiveDate) -> u32 {
    if to <= from {
        return 0;
    }
    let mut months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
    if to.day() < from.day() {
        months -= 1;
    }
    months.max(0) as u32
}

pub fn add_months(day: NaiveDate, months: u32) -> NaiveDate {
    day.checked_add_months(Months::new(months)).unwrap_or(day)
}

/// One of the three hypotheses, from today.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub rate: f64,
    /// At the target date, in euros of then.
    pub value: f64,
    /// The same, in euros of today.
    pub real_value: f64,
    /// Month the target is reached, at most sixty years ahead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached_on: Option<NaiveDate>,
}

/// The planned path, from the start, revision after revision.
#[derive(Debug, Serialize)]
pub struct PlanPoint {
    pub day: NaiveDate,
    pub low: f64,
    pub mid: f64,
    pub high: f64,
}

/// Where things stand today against the central planned path.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub value: f64,
    pub planned: f64,
    pub paid: f64,
    pub planned_paid: f64,
    /// Gain over the money at work, approximate (half the payments count), in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_gain_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub months_left: u32,
    pub cases: [Case; 3],
    /// What reaches the target with the central rate; 0 when it is reached anyway.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needed_monthly: Option<f64>,
    pub plan: Vec<PlanPoint>,
    pub standing: Standing,
}

fn gain_pct(start: f64, end: f64, paid: f64) -> Option<f64> {
    let base = start + paid / 2.0;
    (base > 0.0).then(|| (end - start - paid) / base * 100.0)
}

/// The revision that applies on `day`.
fn applying(goal: &Goal, day: NaiveDate) -> &Revision {
    goal.revisions
        .iter()
        .rev()
        .find(|revision| revision.from_day <= day)
        .unwrap_or(&goal.revisions[0])
}

/// The path planned from the start to the target date; a revision applies from its day on,
/// from the planned values, so that it never rewrites what an earlier one planned.
fn plan(goal: &Goal) -> Vec<PlanPoint> {
    let months = months_between(goal.start_day, goal.target_day);
    let mut values = [goal.start_value; 3];
    let mut points = Vec::with_capacity(months as usize + 1);
    points.push(PlanPoint {
        day: goal.start_day,
        low: values[0],
        mid: values[1],
        high: values[2],
    });
    for month in 0..months {
        let revision = applying(goal, add_months(goal.start_day, month));
        for (value, rate) in values
            .iter_mut()
            .zip([revision.low, revision.mid, revision.high])
        {
            *value = *value * (1.0 + monthly_rate(rate)) + revision.monthly;
        }
        points.push(PlanPoint {
            day: add_months(goal.start_day, month + 1),
            low: values[0],
            mid: values[1],
            high: values[2],
        });
    }
    points
}

/// What the planned path paid up to `day`.
fn planned_paid(goal: &Goal, day: NaiveDate) -> f64 {
    (0..months_between(goal.start_day, day))
        .map(|month| applying(goal, add_months(goal.start_day, month)).monthly)
        .sum()
}

pub fn evaluate(goal: &Goal, today: NaiveDate, value_now: f64, invested_now: f64) -> Evaluation {
    let revision = goal.current();
    let months_left = months_between(today, goal.target_day);
    let case = |rate: f64| {
        let value = grow(value_now, rate, revision.monthly, months_left);
        Case {
            rate,
            value,
            real_value: deflate(value, revision.inflation, months_left),
            reached_on: reach_month(value_now, rate, revision.monthly, goal.target, REACH_LIMIT)
                .map(|month| add_months(today, month)),
        }
    };
    let plan = plan(goal);
    let elapsed = months_between(goal.start_day, today) as usize;
    let planned = plan
        .get(elapsed)
        .or(plan.last())
        .map_or(goal.start_value, |point| point.mid);
    let paid = invested_now - goal.start_invested;
    let planned_paid = planned_paid(goal, today);
    Evaluation {
        months_left,
        cases: [case(revision.low), case(revision.mid), case(revision.high)],
        needed_monthly: needed_monthly(value_now, revision.mid, months_left, goal.target),
        standing: Standing {
            value: value_now,
            planned,
            paid,
            planned_paid,
            gain_pct: gain_pct(goal.start_value, value_now, paid),
            planned_gain_pct: gain_pct(goal.start_value, planned, planned_paid),
        },
        plan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn revision(number: u32, from: &str, monthly: f64) -> Revision {
        Revision {
            revision: number,
            created_at: 0,
            from_day: day(from),
            monthly,
            low: 2.0,
            mid: 5.0,
            high: 8.0,
            inflation: 2.0,
            mid_origin: Origin::Manual,
            mid_period: None,
        }
    }

    fn goal(revisions: Vec<Revision>) -> Goal {
        Goal {
            id: 1,
            name: "Apport".into(),
            scope: "ALL".into(),
            target: 100_000.0,
            target_day: day("2034-12-15"),
            archived: false,
            created_at: 0,
            start_day: day("2024-12-15"),
            start_value: 20_000.0,
            start_invested: 18_000.0,
            revisions,
        }
    }

    fn input() -> Input {
        Input {
            name: "Apport".into(),
            scope: "ALL".into(),
            target: 100_000.0,
            target_day: day("2034-12-15"),
            monthly: 300.0,
            low: 2.0,
            mid: 5.0,
            high: 8.0,
            inflation: 2.0,
            mid_origin: Origin::Manual,
            mid_period: None,
        }
    }

    #[test]
    fn from_the_start_the_example_of_the_plan() {
        // PLAN-6 § 5.2: 20 000 €, 300 € a month, ten years.
        let goal = goal(vec![revision(1, "2024-12-15", 300.0)]);
        let found = evaluate(&goal, day("2024-12-15"), 20_000.0, 18_000.0);
        assert_eq!(found.months_left, 120);
        let values: Vec<f64> = found.cases.iter().map(|case| case.value).collect();
        for (value, expected) in values.iter().zip([64_158.93, 78_886.84, 97_215.78]) {
            assert!((value - expected).abs() < 0.01, "{value}");
        }
        assert!((found.cases[1].real_value - 64_714.69).abs() < 0.01);
        assert!((found.needed_monthly.unwrap() - 436.78).abs() < 0.01);
        assert!(found.cases[1]
            .reached_on
            .is_some_and(|on| on > goal.target_day));
        assert!((found.plan.last().unwrap().mid - 78_886.84).abs() < 0.01);
    }

    #[test]
    fn a_new_revision_leaves_the_earlier_plan_alone() {
        let first = goal(vec![revision(1, "2024-12-15", 250.0)]);
        let both = goal(vec![
            revision(1, "2024-12-15", 250.0),
            revision(2, "2025-06-15", 300.0),
        ]);
        let (a, b) = (plan(&first), plan(&both));
        // Same path until the second revision applies, then above it.
        assert_eq!(a[6].mid, b[6].mid);
        assert!(b[7].mid > a[7].mid);
        assert_eq!(
            planned_paid(&both, day("2025-12-15")),
            6.0 * 250.0 + 6.0 * 300.0
        );
    }

    #[test]
    fn payments_are_told_apart_from_the_gain() {
        let goal = goal(vec![revision(1, "2024-12-15", 300.0)]);
        let found = evaluate(&goal, day("2026-12-15"), 26_949.0, 18_000.0 + 4_550.0);
        assert_eq!(found.standing.paid, 4_550.0);
        assert_eq!(found.standing.planned_paid, 7_200.0);
        assert!(found.standing.planned > found.standing.value);
        assert!(found.standing.gain_pct.is_some() && found.standing.planned_gain_pct.is_some());
    }

    #[test]
    fn a_reached_goal_needs_nothing_more() {
        let goal = goal(vec![revision(1, "2024-12-15", 0.0)]);
        let found = evaluate(&goal, day("2026-12-15"), 150_000.0, 18_000.0);
        assert_eq!(found.needed_monthly, Some(0.0));
        assert_eq!(found.cases[0].reached_on, Some(day("2026-12-15")));
    }

    #[test]
    fn refuses_what_cannot_be() {
        let today = day("2026-12-15");
        assert!(validate(&input(), today).is_ok());
        let past = Input {
            target_day: day("2026-01-01"),
            ..input()
        };
        assert!(validate(&past, today).is_err());
        let unordered = Input {
            low: 6.0,
            ..input()
        };
        assert!(validate(&unordered, today).is_err());
        let ruin = Input {
            low: -100.0,
            ..input()
        };
        assert!(validate(&ruin, today).is_err());
        let empty = Input {
            name: "  ".into(),
            ..input()
        };
        assert!(validate(&empty, today).is_err());
        let nan = Input {
            target: f64::NAN,
            ..input()
        };
        assert!(validate(&nan, today).is_err());
    }

    #[test]
    fn counts_whole_months() {
        assert_eq!(months_between(day("2024-12-15"), day("2034-12-15")), 120);
        assert_eq!(months_between(day("2024-12-15"), day("2025-01-14")), 0);
        assert_eq!(months_between(day("2024-12-15"), day("2025-01-15")), 1);
        assert_eq!(months_between(day("2025-01-15"), day("2024-12-15")), 0);
    }
}
