//! What the yearly fees of the funds would cost over time, and the funds that follow the same
//! index (PLAN-6 § 5.1). A projection on the user's hypotheses, never a recommendation.

use chrono::{Datelike, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::commands::today;
use crate::db::choices::{self as store, UserFund};
use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::equivalents::{self, Fund};
use crate::domain::projection::{with_and_without_fees, yearly_outflow_cost};
use crate::error::AppError;
use crate::state::AppState;
use crate::sync::PriceBoard;
use crate::views::bilan::{check_scope_set, fund_lines, in_scope, read_everything};
use crate::views::fiscalite;

const HORIZONS: [u32; 3] = [10, 20, 30];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeRow {
    isin: String,
    name: String,
    account: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    ter: Option<f64>,
    value: f64,
    /// Value less the cost of the shares held.
    latent: f64,
    /// Absent when the fees are not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: Option<f64>,
    /// Funds of the same index the catalogue or the user lists, this one excluded.
    equivalents: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    known: usize,
    funds: usize,
    known_value: f64,
    funds_value: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeesView {
    years: u32,
    rate_pct: f64,
    monthly: f64,
    rows: Vec<FeeRow>,
    without: f64,
    with: f64,
    cost: f64,
    coverage: Coverage,
    /// Order fees of the last twelve months in the scope.
    yearly_orders: f64,
    /// What they would cost over the horizon, when asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    orders_cost: Option<f64>,
}

fn check(years: u32, rate_pct: f64, monthly: f64) -> Result<(), AppError> {
    if !HORIZONS.contains(&years) {
        return Err(AppError::Invalid("Horizon de 10, 20 ou 30 ans.".into()));
    }
    if !rate_pct.is_finite() || !(-20.0..=30.0).contains(&rate_pct) {
        return Err(AppError::Invalid(
            "Le rendement doit rester entre -20 % et 30 % par an.".into(),
        ));
    }
    if !monthly.is_finite() || !(0.0..=1_000_000.0).contains(&monthly) {
        return Err(AppError::Invalid(
            "Le versement mensuel n'est pas lisible.".into(),
        ));
    }
    Ok(())
}

/// The index Trade Republic names for a fund.
fn underlying(conn: &Connection, isin: &str) -> Result<Option<String>, AppError> {
    Ok(repo::fund_details(conn, isin)?.and_then(|(json, _)| {
        serde_json::from_str::<Value>(&json)
            .ok()?
            .get("underlyingIndex")?
            .as_str()
            .map(str::to_owned)
    }))
}

/// Order fees paid in `scope` over the last 365 days.
fn yearly_orders(conn: &Connection, whose: &Whose, scope: &str, now: i64) -> Result<f64, AppError> {
    let mut statement = conn.prepare(
        "SELECT a.kind, t.fee FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.ts > ?1 AND t.fee <> 0 AND a.family = 'CASH'
           AND (?2 IS NULL OR a.connection_id = ?2)",
    )?;
    let rows = statement
        .query_map(params![now - 365 * 86_400, whose.connection()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(kind, _)| in_scope(scope, kind))
        .map(|(_, fee)| fee.abs())
        .sum())
}

#[tauri::command]
pub async fn fees_projection(
    state: State<'_, AppState>,
    connection: String,
    scope: String,
    years: u32,
    rate_pct: f64,
    monthly: f64,
    with_orders: bool,
) -> Result<FeesView, AppError> {
    let whose = Whose::Of(connection);
    fees_at(
        &state.db,
        &whose,
        &state.prices,
        &scope,
        years,
        rate_pct,
        monthly,
        with_orders,
        today(),
        Utc::now().timestamp(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn fees_at(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    scope: &str,
    years: u32,
    rate_pct: f64,
    monthly: f64,
    with_orders: bool,
    today: NaiveDate,
    now: i64,
) -> Result<FeesView, AppError> {
    check_scope_set(scope)?;
    check(years, rate_pct, monthly)?;
    let (entries, known, extra) = db
        .call({
            let (scope, whose) = (scope.to_owned(), whose.clone());
            move |conn| {
                let (entries, known) = read_everything(conn, &whose, today)?;
                let orders = yearly_orders(conn, &whose, &scope, now)?;
                let mut indices = std::collections::HashMap::new();
                for entry in &entries {
                    if !indices.contains_key(&entry.isin) {
                        let index = equivalents::index_of(
                            &entry.isin,
                            underlying(conn, &entry.isin)?.as_deref(),
                        );
                        let mine = store::user_funds(conn, &entry.isin)?.len();
                        indices.insert(entry.isin.clone(), (index, mine));
                    }
                }
                Ok((entries, known, (orders, indices)))
            }
        })
        .await?;
    let (orders, indices) = extra;
    Ok(project(
        fund_lines(&entries, &known, prices, scope),
        &indices,
        years,
        rate_pct,
        monthly,
        orders,
        with_orders,
    ))
}

type Indices = std::collections::HashMap<String, (Option<&'static equivalents::Index>, usize)>;

fn project(
    lines: Vec<crate::views::bilan::FundLine>,
    indices: &Indices,
    years: u32,
    rate_pct: f64,
    monthly: f64,
    yearly_orders: f64,
    with_orders: bool,
) -> FeesView {
    let known_value: f64 = lines
        .iter()
        .filter(|line| line.ter.is_some())
        .map(|line| line.value)
        .sum();
    let funds_value: f64 = lines.iter().map(|line| line.value).sum();
    let (mut without, mut with) = (0.0, 0.0);
    let mut rows: Vec<FeeRow> = lines
        .iter()
        .map(|line| {
            let cost = line.ter.map(|ter| {
                // The monthly payment goes to the funds whose fees are known, by their weight.
                let share = if known_value > 0.0 {
                    monthly * line.value / known_value
                } else {
                    0.0
                };
                let (a, b) = with_and_without_fees(line.value, ter, rate_pct, share, years);
                without += a;
                with += b;
                a - b
            });
            let (index, mine) = indices.get(&line.isin).copied().unwrap_or((None, 0));
            let listed = index.map_or(0, |index| {
                equivalents::funds_of(index)
                    .iter()
                    .filter(|fund| fund.isin != line.isin)
                    .count()
            });
            FeeRow {
                isin: line.isin.clone(),
                name: line.name.clone(),
                account: line.account.clone(),
                ter: line.ter,
                value: line.value,
                latent: line.latent,
                cost,
                equivalents: listed + mine,
                index: index.map(|index| index.label.clone()),
            }
        })
        .collect();
    // The costliest first, the unknown last.
    rows.sort_by(|a, b| match (a.cost, b.cost) {
        (Some(a), Some(b)) => b.total_cmp(&a),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.name.cmp(&b.name),
    });
    FeesView {
        years,
        rate_pct,
        monthly,
        without,
        with,
        cost: without - with,
        coverage: Coverage {
            known: lines.iter().filter(|line| line.ter.is_some()).count(),
            funds: lines.len(),
            known_value,
            funds_value,
        },
        rows,
        yearly_orders,
        orders_cost: with_orders.then(|| yearly_outflow_cost(yearly_orders, rate_pct, years)),
    }
}

// ---- Funds of the same index ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EquivalentRow {
    isin: String,
    name: String,
    ter: f64,
    cost: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    replication: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distribution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pea: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    stale: bool,
    held: bool,
    /// Added by the user; its id lets it be removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    personal_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// What changing funds would cost on this line, as far as Vigie can tell.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeCost {
    account: String,
    /// The last order fee paid.
    #[serde(skip_serializing_if = "Option::is_none")]
    order_fee: Option<f64>,
    latent: f64,
    /// Tax on the gain of a sale now, at the flat rate; absent on a PEA.
    #[serde(skip_serializing_if = "Option::is_none")]
    tax: Option<f64>,
    tax_rate: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EquivalentsView {
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<String>,
    rows: Vec<EquivalentRow>,
    change: ChangeCost,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineAsked {
    isin: String,
    account: String,
    value: f64,
    latent: f64,
    #[serde(default)]
    ter: Option<f64>,
    years: u32,
    rate_pct: f64,
}

fn last_order_fee(conn: &Connection, whose: &Whose) -> Result<Option<f64>, AppError> {
    Ok(conn
        .query_row(
            "SELECT abs(t.fee) FROM transactions t JOIN accounts a ON a.id = t.account_id
             WHERE t.kind IN ('BUY', 'SELL') AND t.fee <> 0 AND a.family = 'CASH'
               AND (?1 IS NULL OR a.connection_id = ?1)
             ORDER BY t.ts DESC LIMIT 1",
            params![whose.connection()],
            |row| row.get(0),
        )
        .optional()?)
}

fn equivalents_of(
    asked: &LineAsked,
    index: Option<&'static equivalents::Index>,
    mine: Vec<UserFund>,
    day: NaiveDate,
) -> Vec<EquivalentRow> {
    let cost = |ter: f64| {
        let (a, b) = with_and_without_fees(asked.value, ter, asked.rate_pct, 0.0, asked.years);
        a - b
    };
    let listed: Vec<Fund> = index.map(equivalents::funds_of).unwrap_or_default();
    let mut rows: Vec<EquivalentRow> = listed
        .into_iter()
        .map(|fund| EquivalentRow {
            held: fund.isin == asked.isin,
            cost: cost(fund.ter),
            stale: equivalents::is_stale(fund.checked, day),
            isin: fund.isin,
            name: fund.name,
            ter: fund.ter,
            replication: Some(fund.replication),
            distribution: Some(fund.distribution),
            currency: Some(fund.currency),
            pea: Some(fund.pea),
            checked: Some(fund.checked),
            url: Some(fund.url),
            personal_id: None,
            note: None,
        })
        .collect();
    if !rows.iter().any(|row| row.held) {
        if let Some(ter) = asked.ter {
            rows.push(EquivalentRow {
                isin: asked.isin.clone(),
                name: "Le fonds détenu".into(),
                ter,
                cost: cost(ter),
                replication: None,
                distribution: None,
                currency: None,
                pea: None,
                checked: None,
                url: None,
                stale: false,
                held: true,
                personal_id: None,
                note: Some("frais donnés par Trade Republic".into()),
            });
        }
    }
    for fund in mine {
        rows.push(EquivalentRow {
            stale: fund
                .as_of
                .is_some_and(|as_of| equivalents::is_stale(as_of, day)),
            cost: cost(fund.ter),
            held: false,
            isin: fund.other_isin,
            name: fund.name,
            ter: fund.ter,
            replication: None,
            distribution: None,
            currency: None,
            pea: None,
            checked: fund.as_of,
            url: None,
            personal_id: Some(fund.id),
            note: Some(fund.note.unwrap_or_else(|| "ajouté par toi".into())),
        });
    }
    // By name, never by fees.
    rows.sort_by_key(|row| row.name.to_lowercase());
    rows
}

#[tauri::command]
pub async fn fund_equivalents(
    state: State<'_, AppState>,
    connection: String,
    asked: LineAsked,
) -> Result<EquivalentsView, AppError> {
    let whose = Whose::Of(connection);
    check(asked.years, asked.rate_pct, 0.0)?;
    if !asked.value.is_finite() || !asked.latent.is_finite() {
        return Err(AppError::Invalid("Valeur illisible.".into()));
    }
    let isin = asked.isin.clone();
    let day = today();
    let (index, mine, order_fee, rates) = state
        .db
        .call(move |conn| {
            let index = equivalents::index_of(&isin, underlying(conn, &isin)?.as_deref());
            let mine = store::user_funds(conn, &isin)?;
            let rates = fiscalite::flat_rates(conn, day.year())?;
            Ok((index, mine, last_order_fee(conn, &whose)?, rates))
        })
        .await?;
    let tax_rate = rates.ir + rates.ps;
    let tax = (asked.account != "PEA").then(|| asked.latent.max(0.0) * tax_rate / 100.0);
    Ok(EquivalentsView {
        index: index.map(|index| index.label.clone()),
        rows: equivalents_of(&asked, index, mine, day),
        change: ChangeCost {
            account: asked.account.clone(),
            order_fee,
            latent: asked.latent,
            tax,
            tax_rate,
        },
    })
}

#[tauri::command]
pub async fn fund_equivalent_save(
    state: State<'_, AppState>,
    fund: UserFund,
) -> Result<(), AppError> {
    let isin_ok = |text: &str| text.len() == 12 && text.chars().all(|c| c.is_ascii_alphanumeric());
    if !isin_ok(&fund.isin) || !isin_ok(fund.other_isin.trim()) {
        return Err(AppError::Invalid(
            "Un ISIN compte 12 lettres et chiffres.".into(),
        ));
    }
    if fund.name.trim().is_empty() || fund.name.trim().chars().count() > 120 {
        return Err(AppError::Invalid(
            "Le nom doit compter de 1 à 120 caractères.".into(),
        ));
    }
    if !fund.ter.is_finite() || !(0.0..=5.0).contains(&fund.ter) {
        return Err(AppError::Invalid(
            "Les frais courants doivent rester entre 0 et 5 %.".into(),
        ));
    }
    let now = Utc::now().timestamp();
    state
        .db
        .call(move |conn| store::user_fund_save(conn, &fund, now))
        .await
}

#[tauri::command]
pub async fn fund_equivalent_delete(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state
        .db
        .call(move |conn| store::user_fund_delete(conn, id))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::bilan::FundLine;

    fn line(isin: &str, ter: Option<f64>, value: f64) -> FundLine {
        FundLine {
            isin: isin.into(),
            name: format!("Fonds {isin}"),
            account: "PEA".into(),
            ter,
            value,
            latent: 0.0,
        }
    }

    #[test]
    fn sums_the_known_fees_and_leaves_the_unknown_out() {
        let lines = vec![
            line("A", Some(0.20), 10_000.0),
            line("B", Some(0.07), 10_000.0),
            line("C", None, 5_000.0),
        ];
        let view = project(lines, &Indices::new(), 30, 5.0, 0.0, 12.0, true);
        assert!(
            (view.cost - (2_519.35 + 898.46)).abs() < 0.02,
            "{}",
            view.cost
        );
        assert_eq!(view.coverage.known, 2);
        assert_eq!(view.coverage.funds, 3);
        assert_eq!(view.rows[0].isin, "A");
        assert!(view.rows[2].cost.is_none());
        assert!(view.orders_cost.unwrap() > 360.0);
    }

    #[test]
    fn no_fund_no_cost() {
        let view = project(Vec::new(), &Indices::new(), 10, 5.0, 100.0, 0.0, false);
        assert_eq!(view.cost, 0.0);
        assert_eq!(view.coverage.funds, 0);
        assert!(view.orders_cost.is_none());
    }

    #[test]
    fn the_equivalents_keep_the_held_one_and_sort_by_name() {
        let asked = LineAsked {
            isin: "IE00B4L5Y983".into(),
            account: "CTO".into(),
            value: 18_000.0,
            latent: 1_000.0,
            ter: Some(0.2),
            years: 30,
            rate_pct: 5.0,
        };
        let index = equivalents::index_of(&asked.isin, None);
        let rows = equivalents_of(&asked, index, Vec::new(), "2026-12-15".parse().unwrap());
        assert_eq!(rows.iter().filter(|row| row.held).count(), 1);
        let names: Vec<String> = rows.iter().map(|row| row.name.to_lowercase()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        let held = rows.iter().find(|row| row.held).unwrap();
        assert!((held.cost - 4_534.83).abs() < 0.05, "{}", held.cost);
    }

    #[test]
    fn refuses_an_unknown_horizon() {
        assert!(check(15, 5.0, 0.0).is_err());
        assert!(check(30, 50.0, 0.0).is_err());
        assert!(check(30, 5.0, -1.0).is_err());
        assert!(check(10, -3.0, 0.0).is_ok());
    }
}
