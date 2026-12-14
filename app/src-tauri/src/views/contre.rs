//! Calls of the counter-analysis (PLAN-5 § 5.9): the dossier can be read without Claude; the
//! request is only sent when the user asks, and its answer is not kept.

use chrono::{Months, NaiveDate, Utc};
use chrono_tz::Europe::Paris;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use crate::ai::claude_code::Job;
use crate::ai::{self, Access, Request, Tally};
use crate::db::repo;
use crate::domain::counter::{self, Checked, Dossier, Kind, Observation};
use crate::domain::expectations::Origin;
use crate::domain::mirror::close_at;
use crate::error::AppError;
use crate::market::candles::Interval;
use crate::state::AppState;
use crate::views::claude::{options_for, require_access, require_consent, Running, Services};
use crate::views::{attentes, fiche};

const NOT_PUBLISHED: &str = "Claude n'a pas publié de contre-analyse lisible. Réessaie.";
const EMPTY: &str = "Le dossier local est vide pour ce titre : il n'y a rien à discuter.";
const PERIODS: usize = 4;
const HEADLINES: usize = 8;

/// A figure as written in French, at most two decimals; millions for the large ones.
fn french(value: f64) -> String {
    let (value, unit) = if value.abs() >= 1e6 {
        (value / 1e6, " millions")
    } else {
        (value, "")
    };
    let mut text = format!("{value:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    format!("{}{unit}", text.trim_end_matches('.').replace('.', ","))
}

fn date(day: NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

struct Lines(Vec<Observation>);

impl Lines {
    fn add(
        &mut self,
        kind: Kind,
        text: String,
        day: Option<NaiveDate>,
        origin: &str,
        limit: Option<&'static str>,
    ) {
        self.0.push(Observation {
            id: format!("o{}", self.0.len() + 1),
            kind,
            text,
            day: day.map(|day| day.to_string()),
            origin: origin.to_owned(),
            limit,
        });
    }
}

/// Public data of the instrument from the cache: no position, no operation, nothing typed by
/// the user.
pub(crate) async fn dossier(
    services: &Services<'_>,
    isin: &str,
    today: NaiveDate,
) -> Result<Dossier, AppError> {
    let key = isin.to_owned();
    let (row, known) = services
        .db
        .call(move |conn| {
            Ok((
                repo::instrument_get(conn, &key)?,
                attentes::read_known(conn, &key)?,
            ))
        })
        .await?;
    let kind = row.as_ref().map_or("", |row| row.kind.as_str());
    let category = match kind {
        "STOCK" => "Action",
        "ETF" => "Fonds",
        "CRYPTO" => "Crypto-monnaie",
        _ => "Autre",
    };
    let mut lines = Lines(Vec::new());
    if let Some(series) = fiche::chart_series(services.db, isin).await? {
        let candles = services
            .market
            .cached(&series.source, &series.symbol, Interval::D1)
            .await?;
        let closes = fiche::daily_closes(&candles);
        if let Some((&last_day, &last)) = closes.iter().next_back() {
            let origin = format!("cours {} ({})", series.label, series.source);
            for (months, label) in [(1, "un mois"), (3, "trois mois"), (12, "un an")] {
                let then = last_day
                    .checked_sub_months(Months::new(months))
                    .and_then(|day| close_at(&closes, day));
                if let Some(then) = then.filter(|then| *then > 0.0) {
                    lines.add(
                        Kind::Calc,
                        format!(
                            "Variation du cours sur {label} : {} %",
                            french((last / then - 1.0) * 100.0)
                        ),
                        Some(last_day),
                        &origin,
                        Some("sans dividendes"),
                    );
                }
            }
            let since = last_day.checked_sub_months(Months::new(12));
            let highest = closes
                .range(since.unwrap_or(last_day)..)
                .map(|(_, close)| *close)
                .fold(0.0, f64::max);
            if highest > 0.0 {
                lines.add(
                    Kind::Calc,
                    format!(
                        "Écart au plus haut de clôture des douze derniers mois : {} %",
                        french((last / highest - 1.0) * 100.0)
                    ),
                    Some(last_day),
                    &origin,
                    None,
                );
            }
        }
    }

    let mut reported = known.reported;
    reported.retain(|line| line.origin != Origin::Personal);
    reported.sort_by_key(|line| std::cmp::Reverse((line.period_end, line.stamp.observed_at)));
    let mut periods = Vec::new();
    for line in &reported {
        if periods.contains(&line.period_end) {
            continue;
        }
        if periods.len() == PERIODS {
            break;
        }
        periods.push(line.period_end);
        let figures = [
            ("chiffre d'affaires", line.revenue, ""),
            ("bénéfice par action", line.eps, ""),
            ("marge brute", line.gross_margin, " %"),
            ("marge opérationnelle", line.operating_margin, " %"),
        ];
        for (label, value, unit) in figures {
            if let Some(value) = value {
                let currency = line.currency.as_deref().filter(|_| unit.is_empty());
                lines.add(
                    Kind::Fact,
                    format!(
                        "Publié pour la période close le {} : {label} {}{unit}{}",
                        date(line.period_end),
                        french(value),
                        currency.map_or_else(String::new, |code| format!(" {code}"))
                    ),
                    line.stamp.day(),
                    &line.source,
                    None,
                );
            }
        }
    }
    let mut estimates = known.estimates;
    estimates.sort_by_key(|line| std::cmp::Reverse((line.period_end, line.stamp.observed_at)));
    let mut seen = Vec::new();
    for line in &estimates {
        // The user's own estimate stays at home.
        if line.origin == Origin::Personal
            || line.period_end <= today
            || seen.contains(&line.period_end)
        {
            continue;
        }
        seen.push(line.period_end);
        let mut figures = Vec::new();
        if let Some(value) = line.revenue {
            figures.push(format!("chiffre d'affaires {}", french(value)));
        }
        if let Some(value) = line.eps {
            figures.push(format!("bénéfice par action {}", french(value)));
        }
        if !figures.is_empty() {
            lines.add(
                Kind::Fact,
                format!(
                    "Attendu pour la période close le {} : {}",
                    date(line.period_end),
                    figures.join(", ")
                ),
                line.stamp.day(),
                &line.source,
                Some("estimation, pas un résultat"),
            );
        }
    }
    for day in known
        .release_days
        .iter()
        .filter(|day| **day >= today)
        .take(1)
    {
        lines.add(
            Kind::Fact,
            format!("Prochaine publication annoncée le {}", date(*day)),
            Some(*day),
            "Trade Republic",
            None,
        );
    }
    for item in fiche::news_items(services.db, isin)
        .await?
        .into_iter()
        .take(HEADLINES)
    {
        let day = chrono::DateTime::from_timestamp(item.ts, 0)
            .map(|at| at.with_timezone(&Paris).date_naive());
        lines.add(
            Kind::Press,
            item.title,
            day,
            item.source.as_deref().unwrap_or("presse"),
            Some("titre seul, non vérifié"),
        );
    }
    Ok(Dossier {
        name: row.map_or_else(|| isin.to_owned(), |row| row.name),
        category: category.to_owned(),
        observations: lines.0,
    })
}

fn message(dossier: &Dossier, today: NaiveDate) -> Result<String, AppError> {
    let data =
        serde_json::to_string(dossier).map_err(|error| AppError::Invalid(error.to_string()))?;
    // A headline cannot close the block of data.
    let data = data.replace('<', "\\u003c");
    Ok(format!(
        "Date du jour : {}. Cherche ce que je pourrais avoir mal compris.\n<donnees>{data}</donnees>",
        date(today)
    ))
}

fn publication_of(responses: &[ai::ApiResponse]) -> Option<Value> {
    responses
        .iter()
        .flat_map(|response| response.blocks("tool_use"))
        .find(|block| block["name"] == counter::TOOL_NAME)
        .map(|block| block["input"].clone())
}

async fn published(
    services: &Services<'_>,
    access: &Access,
    message: String,
    tally: &mut Tally,
) -> Result<Value, AppError> {
    let options = options_for(services.db, access).await?;
    let tool = counter::tool_definition();
    // No web search: every reference must be a line of the dossier.
    let found = match access {
        Access::Key(key) => {
            let request = Request {
                model: options.model,
                system: Some(counter::SYSTEM),
                effort: "medium",
                max_tokens: ai::MAX_TOKENS,
                tools: vec![tool],
                messages: vec![json!({ "role": "user", "content": message })],
            };
            publication_of(&services.claude.complete(key, &request, tally).await?)
        }
        Access::Subscription => {
            let schema = tool["input_schema"].clone();
            let system = format!(
                "{}\n\nIci, l'outil publier_contre_analyse s'appelle StructuredOutput. Appelle-le une seule fois, à la fin, en suivant cette description :\n{}",
                counter::SYSTEM,
                counter::DESCRIPTION
            );
            let job = Job {
                model: &options.model,
                system: &system,
                effort: "medium",
                prompt: &message,
                web_search: false,
                schema: Some(&schema),
                tools: None,
                max_turns: 6,
            };
            services.code.run(&job, tally, &|_| {}).await?.structured
        }
    };
    found.ok_or_else(|| AppError::Invalid(NOT_PUBLISHED.to_owned()))
}

/// Sends the dossier and checks the answer. Nothing is written but the usage.
pub(crate) async fn run(
    services: &Services<'_>,
    access: &Access,
    isin: &str,
    today: NaiveDate,
    now: i64,
) -> Result<Checked, AppError> {
    let dossier = dossier(services, isin, today).await?;
    if dossier.observations.is_empty() {
        return Err(AppError::Invalid(EMPTY.to_owned()));
    }
    let message = message(&dossier, today)?;
    let mut tally = Tally::default();
    let found = published(services, access, message, &mut tally).await;
    // What was used is paid, whatever came back.
    tally.record(services.db, "ASSISTANT", now).await;
    counter::check(&found?, &dossier).ok_or_else(|| AppError::Invalid(NOT_PUBLISHED.to_owned()))
}

/// What would be sent, to be read before asking.
#[tauri::command]
pub async fn counter_dossier(
    state: State<'_, AppState>,
    isin: String,
) -> Result<Dossier, AppError> {
    let today = Utc::now().with_timezone(&Paris).date_naive();
    dossier(&Services::of(&state), &isin, today).await
}

#[tauri::command]
pub async fn counter_run(
    app: AppHandle,
    state: State<'_, AppState>,
    isin: String,
) -> Result<Checked, AppError> {
    let access = require_access(&state).await?;
    require_consent(&state, access.mode()).await?;
    let running = Running::start(&app, "COUNTER", Some(isin.clone()))?;
    let work = tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let today = Utc::now().with_timezone(&Paris).date_naive();
        let now = Utc::now().timestamp();
        let result = run(&Services::of(&state), &access, &isin, today, now).await;
        drop(running);
        result
    });
    work.await
        .map_err(|error| AppError::Invalid(format!("counter-analysis task failed: {error}")))?
}

#[cfg(test)]
mod tests;
