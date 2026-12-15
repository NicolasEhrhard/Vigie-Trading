//! Goals (PLAN-6 § 5.2): saved hypotheses, the planned path, and what happened since the start.
//! Nothing here is sent anywhere; nothing is a forecast.

use std::collections::BTreeMap;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use tauri::State;

use crate::commands::{today, Entry};
use crate::db::goals::{self as store, Start};
use crate::domain::bilan::{self, paris_day, CurvePoint};
use crate::domain::goals::{self, evaluate, Evaluation, Goal, Input, Revision};
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::market::YAHOO;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::bilan::{check_scope_set, read_everything, scope_curve, BENCHMARKS};

/// The scope as it stands: value now, money put in so far, and the days before.
struct Now {
    value: f64,
    invested: f64,
    curve: Vec<CurvePoint>,
}

fn now_of(entries: &[Entry], prices: &PriceBoard, scope: &str, day: NaiveDate) -> Now {
    let (curve, value, _) = scope_curve(entries, prices, scope, day);
    Now {
        value,
        invested: curve.last().map_or(0.0, |point| point.invested),
        curve,
    }
}

#[derive(Serialize)]
pub struct RealPoint {
    day: NaiveDate,
    value: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalView {
    goal: Goal,
    evaluation: Evaluation,
    /// The value of the scope since the start, about once a week.
    real: Vec<RealPoint>,
    today: NaiveDate,
}

fn view(goal: Goal, now: &Now, day: NaiveDate) -> GoalView {
    let evaluation = evaluate(&goal, day, now.value, now.invested);
    let since: Vec<&CurvePoint> = now
        .curve
        .iter()
        .filter(|point| point.day >= goal.start_day)
        .collect();
    let mut real: Vec<RealPoint> = since
        .iter()
        .enumerate()
        .filter(|(index, _)| index % 7 == 0)
        .map(|(_, point)| RealPoint {
            day: point.day,
            value: point.value,
        })
        .collect();
    if real.last().is_none_or(|point| point.day < day) {
        real.push(RealPoint {
            day,
            value: now.value,
        });
    }
    GoalView {
        goal,
        evaluation,
        real,
        today: day,
    }
}

fn read_goals(
    state: &AppState,
) -> impl std::future::Future<Output = Result<(Vec<Goal>, Vec<Entry>), AppError>> + '_ {
    state.db.call(|conn| {
        let goals = store::list(conn)?;
        let (entries, _) = read_everything(conn, today())?;
        Ok((goals, entries))
    })
}

#[tauri::command]
pub async fn goals_list(state: State<'_, AppState>) -> Result<Vec<GoalView>, AppError> {
    let (goals, entries) = read_goals(&state).await?;
    let day = today();
    let mut scopes: BTreeMap<String, Now> = BTreeMap::new();
    Ok(goals
        .into_iter()
        .map(|goal| {
            let now = scopes
                .entry(goal.scope.clone())
                .or_insert_with(|| now_of(&entries, &state.prices, &goal.scope, day));
            view(goal, now, day)
        })
        .collect())
}

#[tauri::command]
pub async fn goal_get(state: State<'_, AppState>, id: i64) -> Result<GoalView, AppError> {
    let (goals, entries) = read_goals(&state).await?;
    let goal = goals
        .into_iter()
        .find(|goal| goal.id == id)
        .ok_or_else(|| AppError::Invalid("Cet objectif n'existe plus.".into()))?;
    let day = today();
    let now = now_of(&entries, &state.prices, &goal.scope, day);
    Ok(view(goal, &now, day))
}

fn revision_of(input: &Input, number: u32, from_day: NaiveDate, now: i64) -> Revision {
    Revision {
        revision: number,
        created_at: now,
        from_day,
        monthly: input.monthly,
        low: input.low,
        mid: input.mid,
        high: input.high,
        inflation: input.inflation,
        mid_origin: input.mid_origin,
        mid_period: input.mid_period.clone(),
    }
}

/// What the goal would show once saved; nothing is written.
#[tauri::command]
pub async fn goal_preview(
    state: State<'_, AppState>,
    id: Option<i64>,
    input: Input,
) -> Result<GoalView, AppError> {
    let day = today();
    goals::validate(&input, day).map_err(AppError::Invalid)?;
    check_scope_set(&input.scope)?;
    let (goals, entries) = read_goals(&state).await?;
    let now = now_of(&entries, &state.prices, &input.scope, day);
    let stamp = Utc::now().timestamp();
    let goal = match id.and_then(|id| goals.into_iter().find(|goal| goal.id == id)) {
        Some(mut goal) => {
            let next = goal.current().revision + 1;
            goal.name = input.name.trim().to_owned();
            goal.target = input.target;
            goal.target_day = input.target_day;
            goal.revisions.push(revision_of(&input, next, day, stamp));
            goal
        }
        None => Goal {
            id: 0,
            name: input.name.trim().to_owned(),
            scope: input.scope.clone(),
            target: input.target,
            target_day: input.target_day,
            archived: false,
            created_at: stamp,
            start_day: day,
            start_value: now.value,
            start_invested: now.invested,
            revisions: vec![revision_of(&input, 1, day, stamp)],
        },
    };
    Ok(view(goal, &now, day))
}

#[tauri::command]
pub async fn goal_save(
    state: State<'_, AppState>,
    id: Option<i64>,
    base_revision: Option<u32>,
    input: Input,
) -> Result<i64, AppError> {
    let day = today();
    goals::validate(&input, day).map_err(AppError::Invalid)?;
    check_scope_set(&input.scope)?;
    let (_, entries) = read_goals(&state).await?;
    let now = now_of(&entries, &state.prices, &input.scope, day);
    let stamp = Utc::now().timestamp();
    state
        .db
        .call(move |conn| {
            store::save(
                conn,
                id,
                base_revision,
                &input,
                Start {
                    day,
                    value: now.value,
                    invested: now.invested,
                },
                stamp,
            )
        })
        .await
}

#[tauri::command]
pub async fn goal_archive(
    state: State<'_, AppState>,
    id: i64,
    archived: bool,
) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| store::archive(conn, id, archived))
        .await
}

#[tauri::command]
pub async fn goal_delete(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state.db.call(move |conn| store::delete(conn, id)).await
}

// ---- Past returns the central rate can be taken from ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastRate {
    /// In percent per year.
    rate: f64,
    from: NaiveDate,
    to: NaiveDate,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastRates {
    #[serde(skip_serializing_if = "Option::is_none")]
    portfolio: Option<PastRate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    portfolio_note: Option<&'static str>,
    passive: Vec<PastRate>,
}

/// The yearly rate of `closes` over the last `years`, when they reach that far back.
fn index_rate(
    closes: &BTreeMap<NaiveDate, f64>,
    years: u32,
) -> Option<(f64, NaiveDate, NaiveDate)> {
    let (&last_day, &last) = closes.iter().next_back()?;
    let wanted = last_day.checked_sub_months(chrono::Months::new(years * 12))?;
    let (&first_day, &first) = closes.range(wanted..).next()?;
    // A series that starts later than wanted would shorten the period in silence.
    if (first_day - wanted).num_days() > 10 || first <= 0.0 {
        return None;
    }
    let span = (last_day - first_day).num_days() as f64 / 365.25;
    Some((
        ((last / first).powf(1.0 / span) - 1.0) * 100.0,
        first_day,
        last_day,
    ))
}

#[tauri::command]
pub async fn goal_rates(state: State<'_, AppState>, scope: String) -> Result<PastRates, AppError> {
    check_scope_set(&scope)?;
    let (_, entries) = read_goals(&state).await?;
    let day = today();
    let (_, total, holdings) = scope_curve(&entries, &state.prices, &scope, day);
    let annual = bilan::annual_return(&holdings, Utc::now().timestamp(), total);
    let first = holdings
        .iter()
        .flat_map(|holding| &holding.movements)
        .map(|movement| movement.ts)
        .min()
        .and_then(paris_day);
    let portfolio = annual.rate.zip(first).map(|(rate, from)| PastRate {
        rate,
        from,
        to: day,
        label: "ton rendement annuel moyen".into(),
    });
    // Only what is already on this computer: no request is made here.
    let (_, label, symbol) = BENCHMARKS[0];
    let candles = state
        .market
        .cached(YAHOO, symbol, Interval::D1)
        .await
        .unwrap_or_default();
    let closes: BTreeMap<NaiveDate, f64> = candles
        .iter()
        .filter_map(|candle| Some((paris_day(candle.t)?, candle.c)))
        .collect();
    let passive = [5, 10, 20]
        .into_iter()
        .filter_map(|years| {
            let (rate, from, to) = index_rate(&closes, years)?;
            Some(PastRate {
                rate,
                from,
                to,
                label: format!("référence passive {label}, {years} ans"),
            })
        })
        .collect();
    Ok(PastRates {
        portfolio,
        portfolio_note: annual.note,
        passive,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_of_an_index_needs_the_whole_period() {
        let start: NaiveDate = "2016-12-15".parse().unwrap();
        let mut closes = BTreeMap::new();
        closes.insert(start, 100.0);
        closes.insert("2026-12-15".parse().unwrap(), 200.0);
        let (rate, _, _) = index_rate(&closes, 10).unwrap();
        assert!((rate - 7.177).abs() < 0.01, "{rate}");
        assert!(index_rate(&closes, 20).is_none());
        closes.remove(&start);
        closes.insert("2018-01-01".parse().unwrap(), 100.0);
        assert!(index_rate(&closes, 10).is_none());
    }
}
