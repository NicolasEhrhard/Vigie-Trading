//! The tools of the assistant (§ 7.9): they read the data of the application for Claude.
//! A result never carries the number of an account, only `PEA`, `CTO` or `Crypto`.

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Map, Value};

use crate::ai::analysis::object;
use crate::ai::context::{account_name, instrument_context, r2};
use crate::commands::read_entries;
use crate::db::repo::{self, TransactionFilter};
use crate::db::Db;
use crate::domain::bilan::{self, paris_day};
use crate::domain::perf::{self, end_of_day, Holding};
use crate::domain::positions::position;
use crate::error::AppError;
use crate::market::Market;
use crate::sync::PriceBoard;
use crate::views::fiscalite::compute;

const MAX_OPERATIONS: u32 = 200;
const SCOPES: [&str; 4] = ["ALL", "PEA", "CTO", "CRYPTO"];
const KINDS: [&str; 5] = ["ALL", "BUY", "SELL", "DIVIDEND", "INTEREST"];

pub const PORTFOLIO_SUMMARY: &str = "get_portfolio_summary";
pub const TRANSACTIONS: &str = "get_transactions";
pub const GAINS_BY_MONTH: &str = "get_gains_by_month";
pub const INSTRUMENT: &str = "get_instrument";
pub const TAX_YEAR: &str = "get_tax_year";

/// What the tools read.
pub struct Env<'a> {
    pub db: &'a Db,
    pub market: &'a Market,
    pub prices: &'a PriceBoard,
}

fn text() -> Value {
    json!({ "type": "string" })
}

fn choice(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn tool(name: &str, description: &str, properties: &[(&str, Value)]) -> Value {
    json!({
        "name": name,
        "description": description,
        "strict": true,
        "input_schema": object(properties)
    })
}

/// The tools of the assistant, all strict and closed (§ 7.9).
pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            PORTFOLIO_SUMMARY,
            "Valeur, gains par période et positions du portefeuille, pour tous les comptes ou un seul.",
            &[("scope", choice(&SCOPES))],
        ),
        tool(
            TRANSACTIONS,
            "Opérations de l'utilisateur, les plus récentes d'abord, au plus 200. Une chaîne vide veut dire « pas de filtre ».",
            &[
                ("isin", text()),
                ("from", text()),
                ("to", text()),
                ("kind", choice(&KINDS)),
            ],
        ),
        tool(
            GAINS_BY_MONTH,
            "Gain de chaque mois d'une année, hors versements et retraits.",
            &[("scope", choice(&SCOPES)), ("year", json!({ "type": "integer" }))],
        ),
        tool(
            INSTRUMENT,
            "Fiche d'un titre : profil, cours, chiffres clés connus et position de l'utilisateur.",
            &[("isin", text())],
        ),
        tool(
            TAX_YEAR,
            "Estimation fiscale d'une année : ventes du CTO, crypto, dividendes, intérêts, PEA.",
            &[("year", json!({ "type": "integer" }))],
        ),
    ]
}

/// What the screen shows when a tool is used (§ 7.9).
pub async fn step_label(db: &Db, name: &str, input: &Value) -> String {
    match name {
        PORTFOLIO_SUMMARY => "A consulté : le résumé de ton portefeuille".to_owned(),
        TRANSACTIONS => "A consulté : tes opérations".to_owned(),
        GAINS_BY_MONTH => "A consulté : tes gains par mois".to_owned(),
        INSTRUMENT => {
            let isin = input["isin"].as_str().unwrap_or("").to_owned();
            let key = isin.clone();
            let found = db
                .call(move |conn| repo::instrument_get(conn, &key))
                .await
                .ok()
                .flatten();
            let name = found.map_or(isin, |row| row.name);
            format!("A consulté : la fiche de {name}")
        }
        TAX_YEAR => match input["year"].as_i64() {
            Some(year) => format!("A consulté : ta fiscalité {year}"),
            None => "A consulté : ta fiscalité".to_owned(),
        },
        other => format!("A consulté : {other}"),
    }
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::Invalid(message.into())
}

fn scope_of(input: &Value) -> Result<&str, AppError> {
    let scope = input["scope"].as_str().unwrap_or("ALL");
    if SCOPES.contains(&scope) {
        Ok(scope)
    } else {
        Err(invalid(format!("Compte inconnu : {scope}")))
    }
}

fn day_of(value: &Value) -> Result<Option<NaiveDate>, AppError> {
    match value.as_str().map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => text
            .parse::<NaiveDate>()
            .map(Some)
            .map_err(|_| invalid(format!("Date invalide : {text} (AAAA-MM-JJ attendu)"))),
    }
}

fn number(value: Option<f64>) -> Option<Value> {
    value.map(|value| json!(r2(value)))
}

fn put(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_owned(), value);
    }
}

async fn portfolio_summary(
    env: &Env<'_>,
    input: &Value,
    today: NaiveDate,
    now: i64,
) -> Result<Value, AppError> {
    let scope = scope_of(input)?.to_owned();
    let mut entries = env.db.call(read_entries).await?;
    if scope != "ALL" {
        entries.retain(|entry| entry.account_kind == scope);
    }
    let total: f64 = entries.iter().map(|entry| entry.value(env.prices)).sum();
    let holdings: Vec<Holding> = entries
        .iter()
        .map(|entry| entry.holding_now(env.prices))
        .collect();
    let periods: Vec<Value> = perf::periods(&holdings, today, now, total)
        .iter()
        .map(|period| {
            let mut line = Map::new();
            line.insert("label".into(), json!(period.label));
            line.insert("gain".into(), json!(r2(period.gain)));
            put(&mut line, "pct", number(period.pct));
            Value::Object(line)
        })
        .collect();
    let mut held: Vec<_> = entries.iter().filter(|entry| entry.qty > 0.0).collect();
    held.sort_by(|a, b| b.value(env.prices).total_cmp(&a.value(env.prices)));
    let positions: Vec<Value> = held
        .iter()
        .map(|entry| {
            let value = entry.value(env.prices);
            let cost = entry.cost();
            let own = position(entry.holding.movements.iter());
            let mut line = Map::new();
            line.insert("nom".into(), json!(entry.name));
            line.insert("isin".into(), json!(entry.isin));
            line.insert("compte".into(), json!(account_name(&entry.account_kind)));
            line.insert("quantite".into(), json!(entry.qty));
            line.insert("prixDeRevient".into(), json!(r2(own.pru)));
            put(
                &mut line,
                "cours",
                number(entry.price(env.prices).map(|(price, _)| price)),
            );
            line.insert("valeur".into(), json!(r2(value)));
            line.insert(
                "poidsPct".into(),
                json!(if total > 0.0 {
                    r2(value / total * 100.0)
                } else {
                    0.0
                }),
            );
            line.insert("gainLatent".into(), json!(r2(value - cost)));
            put(
                &mut line,
                "gainLatentPct",
                (cost > 0.0).then(|| json!(r2((value / cost - 1.0) * 100.0))),
            );
            line.insert("dividendes".into(), json!(r2(own.dividends)));
            Value::Object(line)
        })
        .collect();
    Ok(json!({ "total": r2(total), "periods": periods, "positions": positions }))
}

fn operation_name(kind: &str) -> &'static str {
    match kind {
        "BUY" => "Achat",
        "SELL" => "Vente",
        "DIVIDEND" => "Dividende",
        _ => "Intérêts",
    }
}

async fn transactions(env: &Env<'_>, input: &Value) -> Result<Value, AppError> {
    let kind = input["kind"].as_str().unwrap_or("ALL");
    if !KINDS.contains(&kind) {
        return Err(invalid(format!("Type d'opération inconnu : {kind}")));
    }
    let isin = input["isin"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let filter = TransactionFilter {
        isin,
        from: day_of(&input["from"])?
            .and_then(|day| day.pred_opt())
            .map(|day| end_of_day(day) + 1),
        to: day_of(&input["to"])?.map(end_of_day),
        kind: kind.to_owned(),
    };
    let mut rows = env
        .db
        .call(move |conn| repo::transactions_filtered(conn, &filter, MAX_OPERATIONS + 1))
        .await?;
    let truncated = rows.len() > MAX_OPERATIONS as usize;
    rows.truncate(MAX_OPERATIONS as usize);
    let operations: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut line = Map::new();
            line.insert(
                "date".into(),
                json!(paris_day(row.ts)
                    .map(|day| day.to_string())
                    .unwrap_or_default()),
            );
            line.insert("compte".into(), json!(account_name(&row.account_kind)));
            line.insert("operation".into(), json!(operation_name(&row.kind)));
            put(
                &mut line,
                "titre",
                row.name.as_ref().map(|name| json!(name)),
            );
            put(&mut line, "isin", row.isin.as_ref().map(|isin| json!(isin)));
            put(
                &mut line,
                "quantite",
                row.shares.map(|shares| json!(shares)),
            );
            line.insert("montant".into(), json!(r2(row.amount)));
            line.insert("frais".into(), json!(r2(row.fee)));
            line.insert("impots".into(), json!(r2(row.tax)));
            Value::Object(line)
        })
        .collect();
    Ok(json!({ "operations": operations, "tronque": truncated }))
}

async fn gains_by_month(
    env: &Env<'_>,
    input: &Value,
    today: NaiveDate,
    now: i64,
) -> Result<Value, AppError> {
    let scope = scope_of(input)?.to_owned();
    let year = input["year"]
        .as_i64()
        .and_then(|year| i32::try_from(year).ok())
        .filter(|year| (1970..=today.year() + 1).contains(year))
        .ok_or_else(|| invalid("Année invalide."))?;
    let mut entries = env.db.call(read_entries).await?;
    if scope != "ALL" {
        entries.retain(|entry| entry.account_kind == scope);
    }
    let total: f64 = entries.iter().map(|entry| entry.value(env.prices)).sum();
    let holdings: Vec<Holding> = entries
        .iter()
        .map(|entry| entry.holding_now(env.prices))
        .collect();
    let months: Vec<Value> = bilan::month_gains(&holdings, year, today, now, total)
        .iter()
        .map(|month| {
            let mut line = Map::new();
            line.insert("mois".into(), json!(format!("{year}-{:02}", month.month)));
            line.insert("gain".into(), json!(r2(month.gain)));
            put(&mut line, "pct", number(month.pct));
            Value::Object(line)
        })
        .collect();
    Ok(json!({ "mois": months }))
}

async fn instrument(env: &Env<'_>, input: &Value, today: NaiveDate) -> Result<Value, AppError> {
    let isin = input["isin"].as_str().map(str::trim).unwrap_or("");
    if isin.is_empty() {
        return Err(invalid("Il faut un ISIN."));
    }
    let known = env.db.call({
        let isin = isin.to_owned();
        move |conn| repo::instrument_get(conn, &isin)
    });
    if known.await?.is_none() {
        return Err(invalid(format!("Titre inconnu : {isin}")));
    }
    let context = instrument_context(env.db, env.market, env.prices, isin, today).await?;
    Ok(context.without_candles())
}

/// Rounds every number to cents, so that the answer stays short. Quantities keep six decimals.
fn rounded(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => {
            json!(r2(number.as_f64().unwrap_or_default()))
        }
        Value::Array(items) => Value::Array(items.into_iter().map(rounded).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| {
                    let value = match (key.as_str(), &value) {
                        ("qty", Value::Number(number)) => {
                            json!((number.as_f64().unwrap_or_default() * 1e6).round() / 1e6)
                        }
                        _ => rounded(value),
                    };
                    (key, value)
                })
                .collect(),
        ),
        other => other,
    }
}

async fn tax_year(env: &Env<'_>, input: &Value, today: NaiveDate) -> Result<Value, AppError> {
    let year = input["year"]
        .as_i64()
        .and_then(|year| i32::try_from(year).ok())
        .filter(|year| (1970..=today.year() + 1).contains(year))
        .ok_or_else(|| invalid("Année invalide."))?;
    let result = compute(env.db, env.prices, year, today).await?;
    let value = serde_json::to_value(result).map_err(|error| invalid(error.to_string()))?;
    Ok(rounded(value))
}

/// Runs a tool. The error is the text given back to Claude with `is_error`.
pub async fn run(
    env: &Env<'_>,
    name: &str,
    input: &Value,
    today: NaiveDate,
    now: i64,
) -> Result<Value, String> {
    let result = match name {
        PORTFOLIO_SUMMARY => portfolio_summary(env, input, today, now).await,
        TRANSACTIONS => transactions(env, input).await,
        GAINS_BY_MONTH => gains_by_month(env, input, today, now).await,
        INSTRUMENT => instrument(env, input, today).await,
        TAX_YEAR => tax_year(env, input, today).await,
        other => Err(invalid(format!("Outil inconnu : {other}"))),
    };
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::context::test_data::{database, day, ISIN, SECRET_ACCOUNT};
    use crate::domain::classify::Kind;
    use crate::tr::export::Operation;

    const NOW: i64 = 1_796_000_000;

    #[test]
    fn every_tool_is_strict_and_closed() {
        let tools = definitions();
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "get_portfolio_summary",
                "get_transactions",
                "get_gains_by_month",
                "get_instrument",
                "get_tax_year"
            ]
        );
        for tool in &tools {
            assert_eq!(tool["strict"], true, "{}", tool["name"]);
            let schema = &tool["input_schema"];
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            let properties = schema["properties"].as_object().unwrap();
            let required: Vec<&str> = schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| name.as_str().unwrap())
                .collect();
            assert_eq!(properties.len(), required.len());
            for name in properties.keys() {
                assert!(required.contains(&name.as_str()), "{name} is not required");
            }
            assert!(!tool["description"].as_str().unwrap().is_empty());
        }
        assert_eq!(
            tools[1]["description"],
            "Opérations de l'utilisateur, les plus récentes d'abord, au plus 200. Une chaîne vide veut dire « pas de filtre »."
        );
        assert_eq!(
            tools[1]["input_schema"]["properties"]["kind"]["enum"],
            json!(["ALL", "BUY", "SELL", "DIVIDEND", "INTEREST"])
        );
        assert_eq!(
            tools[2]["input_schema"]["properties"]["year"]["type"],
            "integer"
        );
        assert_eq!(
            tools[4]["description"],
            "Estimation fiscale d'une année : ventes du CTO, crypto, dividendes, intérêts, PEA."
        );
        assert_eq!(
            tools[4]["input_schema"]["properties"]["year"]["type"],
            "integer"
        );
    }

    fn operation(
        id: &str,
        kind: Kind,
        tr_type: &str,
        ts: i64,
        isin: Option<&str>,
        amount: f64,
    ) -> Operation {
        Operation {
            id: id.to_owned(),
            account_id: SECRET_ACCOUNT.to_owned(),
            ts,
            kind,
            tr_type: tr_type.to_owned(),
            isin: isin.map(str::to_owned),
            symbol: None,
            shares: isin.map(|_| 1.0),
            price: None,
            amount,
            fee: 0.0,
            tax: 1.5,
            raw: format!("{{\"account\":\"{SECRET_ACCOUNT}\"}}"),
        }
    }

    async fn env_with_operations() -> (Db, Market, PriceBoard) {
        let (db, market, prices) = database().await;
        db.call(|conn| {
            repo::transactions_upsert(
                conn,
                &[
                    operation("sell", Kind::Sell, "SELL", 1_770_000_000, Some(ISIN), 80.0),
                    operation(
                        "div2",
                        Kind::Dividend,
                        "DIVIDEND",
                        1_775_000_000,
                        Some(ISIN),
                        12.0,
                    ),
                    operation(
                        "int",
                        Kind::Ignore,
                        "INTEREST_PAYMENT",
                        1_776_000_000,
                        None,
                        3.0,
                    ),
                ],
            )
        })
        .await
        .unwrap();
        (db, market, prices)
    }

    async fn call(env: &Env<'_>, name: &str, input: Value) -> Result<Value, String> {
        run(env, name, &input, day(2026, 11, 30), NOW).await
    }

    #[tokio::test]
    async fn the_dividend_filter_gives_only_dividends() {
        let (db, market, prices) = env_with_operations().await;
        let env = Env {
            db: &db,
            market: &market,
            prices: &prices,
        };
        let all = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "", "to": "", "kind": "ALL" }),
        )
        .await
        .unwrap();
        // Buy, dividend, sale, dividend, interest.
        assert_eq!(all["operations"].as_array().unwrap().len(), 5);
        assert_eq!(all["tronque"], false);
        let dividends = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "", "to": "", "kind": "DIVIDEND" }),
        )
        .await
        .unwrap();
        let rows = dividends["operations"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row["operation"] == "Dividende"));
        // The most recent first.
        assert_eq!(rows[0]["montant"], 12.0);
        assert_eq!(rows[0]["compte"], "PEA");
        assert_eq!(rows[0]["titre"], "TotalEnergies");
        assert_eq!(rows[0]["impots"], 1.5);
        let interest = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "", "to": "", "kind": "INTEREST" }),
        )
        .await
        .unwrap();
        assert_eq!(interest["operations"].as_array().unwrap().len(), 1);
        assert_eq!(interest["operations"][0]["operation"], "Intérêts");
        assert!(interest["operations"][0].get("isin").is_none());
        let sells = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": ISIN, "from": "", "to": "", "kind": "SELL" }),
        )
        .await
        .unwrap();
        assert_eq!(sells["operations"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_dates_bound_the_operations() {
        let (db, market, prices) = env_with_operations().await;
        let env = Env {
            db: &db,
            market: &market,
            prices: &prices,
        };
        // 1_775_000_000 is 2026-04-01; 1_776_000_000 is 2026-04-12.
        let april = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "2026-04-01", "to": "2026-04-11", "kind": "ALL" }),
        )
        .await
        .unwrap();
        assert_eq!(april["operations"].as_array().unwrap().len(), 1);
        assert_eq!(april["operations"][0]["date"], "2026-04-01");
        let error = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "hier", "to": "", "kind": "ALL" }),
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("Date invalide"));
        let error = call(
            &env,
            TRANSACTIONS,
            json!({ "isin": "", "from": "", "to": "", "kind": "TOUT" }),
        )
        .await
        .unwrap_err();
        assert!(error.starts_with("Type d'opération inconnu"));
    }

    #[tokio::test]
    async fn no_result_has_the_number_of_an_account() {
        let (db, market, prices) = env_with_operations().await;
        let env = Env {
            db: &db,
            market: &market,
            prices: &prices,
        };
        let inputs = [
            (PORTFOLIO_SUMMARY, json!({ "scope": "ALL" })),
            (PORTFOLIO_SUMMARY, json!({ "scope": "PEA" })),
            (
                TRANSACTIONS,
                json!({ "isin": "", "from": "", "to": "", "kind": "ALL" }),
            ),
            (GAINS_BY_MONTH, json!({ "scope": "ALL", "year": 2026 })),
            (INSTRUMENT, json!({ "isin": ISIN })),
            (TAX_YEAR, json!({ "year": 2026 })),
        ];
        for (name, input) in inputs {
            let result = call(&env, name, input).await.unwrap();
            let text = result.to_string();
            assert!(
                !text.contains(SECRET_ACCOUNT),
                "{name} shows an account number"
            );
            assert!(!text.contains("ACC-"), "{name}");
        }
    }

    #[tokio::test]
    async fn answers_for_the_portfolio_the_months_and_an_instrument() {
        let (db, market, prices) = env_with_operations().await;
        let env = Env {
            db: &db,
            market: &market,
            prices: &prices,
        };
        let summary = call(&env, PORTFOLIO_SUMMARY, json!({ "scope": "PEA" }))
            .await
            .unwrap();
        assert_eq!(summary["periods"].as_array().unwrap().len(), 6);
        let positions = summary["positions"].as_array().unwrap();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0]["nom"], "TotalEnergies");
        assert_eq!(positions[0]["quantite"], 10.0);
        assert_eq!(positions[0]["cours"], 70.0);
        assert_eq!(positions[0]["valeur"], 700.0);
        assert_eq!(summary["total"], 700.0);
        let none = call(&env, PORTFOLIO_SUMMARY, json!({ "scope": "CRYPTO" }))
            .await
            .unwrap();
        assert!(none["positions"].as_array().unwrap().is_empty());
        let months = call(
            &env,
            GAINS_BY_MONTH,
            json!({ "scope": "ALL", "year": 2026 }),
        )
        .await
        .unwrap();
        assert_eq!(months["mois"].as_array().unwrap().len(), 11);
        assert_eq!(months["mois"][0]["mois"], "2026-01");
        assert!(call(
            &env,
            GAINS_BY_MONTH,
            json!({ "scope": "ALL", "year": 1900 })
        )
        .await
        .is_err());
        let sheet = call(&env, INSTRUMENT, json!({ "isin": ISIN }))
            .await
            .unwrap();
        assert_eq!(sheet["titre"]["nom"], "TotalEnergies");
        assert!(sheet.get("bougiesJour").is_none() && sheet.get("bougiesSemaine").is_none());
        assert_eq!(
            call(&env, INSTRUMENT, json!({ "isin": "XX0000000000" }))
                .await
                .unwrap_err(),
            "Titre inconnu : XX0000000000"
        );
        assert_eq!(
            call(&env, "autre_outil", json!({})).await.unwrap_err(),
            "Outil inconnu : autre_outil"
        );
    }

    #[tokio::test]
    async fn answers_with_the_tax_of_a_year() {
        let (db, market, prices) = env_with_operations().await;
        let env = Env {
            db: &db,
            market: &market,
            prices: &prices,
        };
        let result = call(&env, TAX_YEAR, json!({ "year": 2026 })).await.unwrap();
        for key in [
            "summary",
            "ctoSales",
            "cryptoSales",
            "income",
            "carry",
            "pea",
            "whatIf",
            "rates",
        ] {
            assert!(result.get(key).is_some(), "{key}");
        }
        // Two dividends and an interest line in the example, in two different lines.
        let labels: Vec<&str> = result["income"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["Dividendes du PEA", "Intérêts des espèces"]);
        assert_eq!(result["rates"]["ps"], 18.6);
        assert_eq!(
            call(&env, TAX_YEAR, json!({ "year": 1900 }))
                .await
                .unwrap_err(),
            "Année invalide."
        );
    }

    #[tokio::test]
    async fn writes_the_step_of_each_tool() {
        let (db, _, _) = database().await;
        assert_eq!(
            step_label(&db, PORTFOLIO_SUMMARY, &json!({})).await,
            "A consulté : le résumé de ton portefeuille"
        );
        assert_eq!(
            step_label(&db, TRANSACTIONS, &json!({})).await,
            "A consulté : tes opérations"
        );
        assert_eq!(
            step_label(&db, GAINS_BY_MONTH, &json!({})).await,
            "A consulté : tes gains par mois"
        );
        assert_eq!(
            step_label(&db, INSTRUMENT, &json!({ "isin": ISIN })).await,
            "A consulté : la fiche de TotalEnergies"
        );
        assert_eq!(
            step_label(&db, TAX_YEAR, &json!({ "year": 2025 })).await,
            "A consulté : ta fiscalité 2025"
        );
    }
}
