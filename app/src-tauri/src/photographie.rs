//! La photographie de référence de l'étape 7 (PLAN-7 § 7.1).
//!
//! Une base v8 figée (`tests/photographie/base_v8.sql`, données fictives écrites à la main) est
//! copiée dans une base temporaire, ouverte par `Db::open` (qui la migre à la version courante),
//! puis interrogée par les fonctions internes qui servent les écrans, à une date et une heure
//! fixes. Chaque réponse est comparée, à l'octet près, au fichier de `tests/photographie/attendu/`.
//!
//! Pour enregistrer de nouveau la référence : `VIGIE_PHOTO=enregistrer cargo test photographie`.
//! Cela n'est permis que pour une différence voulue, dans un commit séparé (§ 7.1 c).
//!
//! Aucun réseau, aucune horloge : tout vient de `TODAY`, `NOW` et du `PriceBoard` rempli ici.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use crate::ai::context::{brief_context, instrument_context};
use crate::ai::tools::{self, Env};
use crate::commands::{
    day_points, portfolio_summary_at, position_detail_at, read_entries, watchlist_items, DayPrices,
};
use crate::db::insurance as contracts;
use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::insurance;
use crate::error::{AppError, ErrorLog};
use crate::market::candles::Candle;
use crate::market::Market;
use crate::sync::{quantity_gaps, LivePrice, PriceBoard};
use crate::views::bilan::{benchmark_at, bilan_at, stress_positions_at};
use crate::views::dollar::{american, dollar_from};
use crate::views::fiche::{history_lines, read_stored, sheet_position};
use crate::views::insurance::insurance_of;
use crate::views::projection::{past_rates_at, projection_at};
use crate::views::repartition::target_at;
use crate::views::stress::exposure_view;
use crate::views::{briefing, fiscalite, frais};

const BASE: &str = include_str!("../tests/photographie/base_v8.sql");
const RECORD: &str = "VIGIE_PHOTO";
/// Le 15 décembre 2026, 14 h à Paris.
const NOW: i64 = 1_797_339_600;
const SCOPES: [&str; 4] = ["ALL", "PEA", "CTO", "CRYPTO"];
const AXES: [&str; 4] = ["account", "kind", "sector", "country"];
const ALPHA: &str = "XX0000000001";
const BETA: &str = "US0000000002";
const GAMMA: &str = "XX0000000003";
const COIN_ONE: &str = "XX0000000006";
const COIN_TWO: &str = "XX0000000007";
const ZETA: &str = "XX0000000009";
/// Largeur au-delà de laquelle un tableau ou un objet passe sur plusieurs lignes.
const WIDTH: usize = 100;

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/photographie/attendu")
}

// ---- Écriture stable ---------------------------------------------------------------------

/// Le JSON d'une valeur sur une ligne, clés triées.
fn compact(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(compact).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", json!(key), compact(&map[key])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        scalar => scalar.to_string(),
    }
}

/// Une ligne par élément, sauf ce qui tient dans `WIDTH` : le diff nomme alors une ligne utile.
fn render(value: &Value, indent: usize, out: &mut String) {
    let flat = compact(value);
    if flat.chars().count() <= WIDTH || !matches!(value, Value::Array(_) | Value::Object(_)) {
        out.push_str(&flat);
        return;
    }
    let pad = |out: &mut String, depth: usize| out.push_str(&" ".repeat(depth));
    match value {
        Value::Array(items) => {
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                pad(out, indent + 2);
                render(item, indent + 2, out);
                out.push_str(if index + 1 < items.len() { ",\n" } else { "\n" });
            }
            pad(out, indent);
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str("{\n");
            for (index, key) in keys.iter().enumerate() {
                pad(out, indent + 2);
                out.push_str(&format!("{}: ", json!(key)));
                render(&map[*key], indent + 2, out);
                out.push_str(if index + 1 < keys.len() { ",\n" } else { "\n" });
            }
            pad(out, indent);
            out.push('}');
        }
        _ => {}
    }
}

fn json_text(value: &Value) -> String {
    let mut out = String::new();
    render(value, 0, &mut out);
    out.push('\n');
    out
}

/// Ce que les photographies ont vu pendant l'essai.
struct Shots {
    /// Le dossier des réponses attendues.
    folder: PathBuf,
    record: bool,
    seen: BTreeSet<String>,
    failures: Vec<String>,
}

impl Shots {
    fn new() -> Self {
        Self::in_folder(folder())
    }

    fn in_folder(folder: PathBuf) -> Self {
        Self {
            folder,
            record: std::env::var(RECORD).is_ok_and(|value| value == "enregistrer"),
            seen: BTreeSet::new(),
            failures: Vec::new(),
        }
    }

    /// Une réponse, enregistrée ou comparée. Une erreur est une réponse comme une autre.
    fn json<T: Serialize>(&mut self, name: &str, answer: Result<T, AppError>) {
        let value = match answer {
            Ok(answer) => serde_json::to_value(answer).expect("serialisable"),
            Err(error) => json!({ "erreur": error.to_string() }),
        };
        self.text(&format!("{name}.json"), json_text(&value));
    }

    fn text(&mut self, file: &str, text: String) {
        assert!(
            self.seen.insert(file.to_owned()),
            "photographie nommée deux fois : {file}"
        );
        let path = self.folder.join(file);
        if self.record {
            std::fs::create_dir_all(&self.folder).expect("dossier");
            std::fs::write(&path, text).expect("écriture");
            return;
        }
        let expected = match std::fs::read_to_string(&path) {
            Ok(content) => content.replace("\r\n", "\n"),
            Err(_) => {
                self.failures
                    .push(format!("{file} : fichier attendu absent"));
                return;
            }
        };
        if expected != text {
            self.failures
                .push(format!("{file} : {}", first_lines(&expected, &text)));
        }
    }

    /// Échoue en nommant chaque fichier qui diffère, ou garde la référence à jour.
    fn finish(self) {
        let stale: Vec<String> = std::fs::read_dir(&self.folder)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                    .filter(|name| !self.seen.contains(name))
                    .collect()
            })
            .unwrap_or_default();
        if self.record {
            for name in &stale {
                let _ = std::fs::remove_file(self.folder.join(name));
            }
            println!("photographie : {} fichiers enregistrés", self.seen.len());
            return;
        }
        let mut failures = self.failures;
        for name in stale {
            failures.push(format!("{name} : fichier attendu que plus rien ne produit"));
        }
        assert!(
            failures.is_empty(),
            "La photographie a changé ({} fichier(s)) :\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}

/// Le dossier de la photographie d'IG, à côté de l'ancienne sans y toucher (PLAN-9 lot 103).
fn folder_ig() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/photographie/attendu-ig")
}

/// Les premières lignes qui diffèrent, pour que l'échec dise où regarder.
fn first_lines(expected: &str, got: &str) -> String {
    let (expected, got): (Vec<&str>, Vec<&str>) =
        (expected.lines().collect(), got.lines().collect());
    let mut found = Vec::new();
    for index in 0..expected.len().max(got.len()) {
        let (left, right) = (expected.get(index), got.get(index));
        if left != right {
            found.push(format!(
                "ligne {} : attendu {} ; obtenu {}",
                index + 1,
                left.map_or("(rien)".to_owned(), |line| line
                    .trim()
                    .chars()
                    .take(120)
                    .collect()),
                right.map_or("(rien)".to_owned(), |line| line
                    .trim()
                    .chars()
                    .take(120)
                    .collect()),
            ));
            if found.len() == 3 {
                break;
            }
        }
    }
    found.join(" | ")
}

// ---- Entrées figées ----------------------------------------------------------------------

/// La base v8 figée, copiée dans un fichier temporaire puis ouverte (donc migrée).
fn open_frozen() -> (Db, PathBuf) {
    // One file per call: the tests run side by side.
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("vigie-photo-{}-{number}.db", std::process::id()));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    {
        let conn = Connection::open(&path).expect("base temporaire");
        conn.execute_batch(BASE).expect("base_v8.sql");
    }
    (Db::open(&path).expect("migration de la base figée"), path)
}

fn live(price: f64, previous_close: f64) -> LivePrice {
    LivePrice {
        price,
        previous_close,
        day: Some(today()),
    }
}

/// Les cours en direct : toujours les mêmes.
fn price_board() -> PriceBoard {
    let prices = PriceBoard::default();
    prices.update(ALPHA, live(72.4, 71.9));
    prices.update(BETA, live(118.0, 117.2));
    prices.update(GAMMA, live(95.2, 94.8));
    prices.update(COIN_ONE, live(950.0, 940.0));
    prices.update(COIN_TWO, live(260.0, 255.0));
    prices.update(ZETA, live(33.3, 33.1));
    prices
}

/// Les cours de la journée, un point toutes les demi-heures depuis 8 h UTC.
fn day_history() -> DayPrices {
    let open = 1_797_321_600;
    let series = |first: f64, step: f64| -> Vec<(i64, f64)> {
        (0..10)
            .map(|index| (open + index * 1800, first + step * index as f64))
            .collect()
    };
    HashMap::from([
        (ALPHA.to_owned(), series(71.9, 0.1)),
        (GAMMA.to_owned(), series(94.8, 0.08)),
        (COIN_ONE.to_owned(), series(940.0, 2.0)),
        (COIN_TWO.to_owned(), series(255.0, 0.5)),
    ])
}

async fn candles_of(db: &Db, source: &'static str, symbol: &'static str) -> Vec<Candle> {
    db.call(move |conn| repo::candles(conn, source, symbol, "1d"))
        .await
        .expect("bougies")
}

// ---- La photographie ---------------------------------------------------------------------

#[tokio::test]
async fn photographie_des_ecrans() {
    let (db, path) = open_frozen();
    photographier(db, path).await;
}

/// Les pages de Trade Republic ne changent pas d'un octet quand un autre courtier détient les
/// mêmes titres, en suit d'autres, et a sa propre cible, ses lectures et son brief (PLAN-11 D1).
#[tokio::test]
async fn photographie_des_ecrans_avec_un_second_courtier() {
    if std::env::var(RECORD).is_ok() {
        return;
    }
    let (db, path) = open_frozen();
    db.call(|conn| {
        conn.execute_batch(
            "INSERT INTO connections(id, broker, label, environment)
               VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency) VALUES
               ('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR'),
               ('xtb:2', 'PEA', 'PEA', 'xtb', '2', 'CASH', 'EUR');"
        )?;
        for (index, isin) in [ALPHA, BETA, GAMMA, ZETA].into_iter().enumerate() {
            for account in ["xtb:1", "xtb:2"] {
                conn.execute(
                    "INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
                     VALUES(?1, ?2, 40, ?3, 'xtb')",
                    rusqlite::params![account, isin, NOW],
                )?;
                for (kind, day, amount) in
                    [("BUY", 400, 5_000.0), ("SELL", 200, 900.0), ("DIVIDEND", 3, 70.0)]
                {
                    conn.execute(
                        "INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, isin,
                                                  shares, price, amount, fee, tax, raw, connection_id)
                         VALUES(?1, ?2, ?3, ?4, ?4, 'NONE', ?5, 45, 10, ?6, 3, 2, '{}', 'xtb')",
                        rusqlite::params![
                            format!("{account}:{index}:{kind}"),
                            account,
                            NOW - day * 86_400,
                            kind,
                            isin,
                            amount
                        ],
                    )?;
                }
            }
        }
        repo::local_watch_add(conn, &Whose::of("xtb"), COIN_TWO)?;
        repo::setting_set(conn, "briefing.read_at:xtb", &NOW.to_string())?;
        let half = |label: &str| crate::domain::allocation::Target {
            label: label.into(),
            pct: 50.0,
        };
        crate::db::choices::target_save(
            conn,
            "xtb",
            "ALL",
            "kind",
            &[half("Actions"), half("ETF")],
            None,
            NOW,
        )?;
        Ok(())
    })
    .await
    .unwrap();
    // Ce courtier a bien ses chiffres à lui.
    let other = portfolio_summary_at(&db, &Whose::of("xtb"), &price_board(), "ALL", today(), NOW)
        .await
        .unwrap();
    assert!(
        serde_json::to_value(other).unwrap()["total"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    photographier(db, path).await;
}

/// Un support d'assurance vie coté `price` le `day`, payé 8 € la part.
fn insured_line(isin: &str, count: f64, price: f64, day: NaiveDate) -> insurance::Line {
    insurance::Line {
        name: format!("Support {isin}"),
        isin: Some(isin.into()),
        kind: insurance::Kind::Fund,
        units: Some(insurance::Units { count, price, day }),
        amount: count * price,
        cost: Some(8.0),
    }
}

/// Les pages de Trade Republic ne changent pas d'un octet quand une assurance vie détient les
/// mêmes titres, avec leurs clôtures (PLAN-14 D1).
#[tokio::test]
async fn photographie_des_ecrans_avec_une_assurance_vie() {
    if std::env::var(RECORD).is_ok() {
        return;
    }
    let (db, path) = open_frozen();
    let value = db
        .call(|conn| {
            crate::db::connections::ensure(conn, "linxea", "LINXEA", "Linxea", "LIVE", NOW)?;
            let contract = contracts::contract_save(conn, "linxea", "10000002", "Contrat inventé")?;
            let day = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
            let lines = [ALPHA, BETA, GAMMA, ZETA].map(|isin| insured_line(isin, 40.0, 10.0, day));
            let statement = contracts::Statement {
                day,
                lines: lines.to_vec(),
            };
            contracts::statement_save(conn, contract, &statement, NOW)?;
            contracts::stamp(conn, "linxea", NOW)?;
            for isin in [ALPHA, BETA, GAMMA, ZETA] {
                let closes = [(day, 10.0), (day.succ_opt().unwrap(), 11.0)];
                crate::db::quotes::save(conn, isin, "ESSAI", &closes)?;
            }
            Ok(insurance_of(conn, "linxea")?.map(|view| view.value))
        })
        .await
        .unwrap();
    // Le contrat a bien ses chiffres à lui.
    assert_eq!(value, Some(4.0 * 40.0 * 11.0));
    photographier(db, path).await;
}

async fn photographier(db: Db, path: PathBuf) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let prices = price_board();
    let mut shots = Shots::new();
    let today = today();

    // Marchés
    for scope in SCOPES {
        shots.json(
            &format!("marches-resume-{scope}"),
            portfolio_summary_at(&db, &Whose::of("tr"), &prices, scope, today, NOW).await,
        );
    }
    for (name, isin) in [("alpha", ALPHA), ("beta", BETA), ("coin-one", COIN_ONE)] {
        shots.json(
            &format!("marches-position-{name}"),
            position_detail_at(&db, &Whose::of("tr"), &prices, isin, today, NOW).await,
        );
    }
    let entries = db
        .call(|conn| read_entries(conn, &Whose::of("tr")))
        .await
        .unwrap();
    shots.json(
        "marches-courbe-du-jour",
        Ok::<_, AppError>(day_points(&entries, &day_history(), &prices, today, NOW)),
    );
    shots.json(
        "marches-liste-de-suivi",
        watchlist_items(&db, &Whose::of("tr"), &prices, today).await,
    );

    // Bilan
    let world = candles_of(&db, "YAHOO", "EUNL.DE").await;
    for scope in SCOPES {
        for year in [2025, 2026] {
            shots.json(
                &format!("bilan-{scope}-{year}"),
                bilan_at(&db, &Whose::of("tr"), &prices, scope, year, today, NOW).await,
            );
        }
        shots.json(
            &format!("bilan-reference-{scope}"),
            benchmark_at(&db, &Whose::of("tr"), scope, "MSCI World", &world, today).await,
        );
        let positions = stress_positions_at(&db, &Whose::of("tr"), &prices, scope, today).await;
        shots.text(
            &format!("bilan-positions-simulation-{scope}.txt"),
            format!("{positions:#?}\n"),
        );
        if let Ok(positions) = &positions {
            shots.json(
                &format!("bilan-exposition-{scope}"),
                Ok::<_, AppError>(exposure_view(positions, today)),
            );
        }
        let dollars = candles_of(&db, "YAHOO", "EURUSD=X").await;
        let (held, wanted) = (prices.clone(), scope.to_owned());
        let value = db
            .call(move |conn| american(conn, &Whose::of("tr"), &held, &wanted))
            .await
            .unwrap();
        shots.json(
            &format!("bilan-dollar-{scope}"),
            Ok::<_, AppError>(
                (value > 0.0)
                    .then(|| dollar_from(value, &dollars))
                    .flatten(),
            ),
        );
    }

    // Fiscalité
    for year in [2024, 2025, 2026] {
        shots.json(
            &format!("fiscalite-calcul-{year}"),
            fiscalite::compute(&db, &Whose::of("tr"), &prices, year, today).await,
        );
        shots.json(
            &format!("fiscalite-ecran-{year}"),
            fiscalite::screen(&db, &Whose::of("tr"), &prices, year, today).await,
        );
    }

    // Frais, projection, cible
    let plan: crate::domain::projection::Plan = serde_json::from_value(json!({
        "monthly": 300.0, "payUntil": 2035, "yearlyWithdrawal": 12000.0,
        "withdrawFrom": 2040, "rate": 4.0, "horizon": 2060, "objective": 500000.0
    }))
    .unwrap();
    for scope in SCOPES {
        for years in [10, 30] {
            shots.json(
                &format!("frais-{scope}-{years}-ans"),
                frais::fees_at(
                    &db,
                    &Whose::of("tr"),
                    &prices,
                    scope,
                    years,
                    5.0,
                    100.0,
                    true,
                    today,
                    NOW,
                )
                .await,
            );
        }
        shots.json(
            &format!("projection-{scope}"),
            projection_at(&db, &Whose::of("tr"), &prices, scope, &plan, today).await,
        );
        shots.json(
            &format!("taux-passes-{scope}"),
            past_rates_at(&db, &Whose::of("tr"), &prices, scope, &world, today, NOW).await,
        );
        for axis in AXES {
            shots.json(
                &format!("cible-{scope}-{axis}"),
                target_at(&db, &Whose::of("tr"), &prices, scope, axis, today).await,
            );
        }
    }

    // Tableau de bord
    for scope in SCOPES {
        let wanted = scope.to_owned();
        shots.json(
            &format!("tableau-de-bord-{scope}"),
            db.call(move |conn| briefing::read(conn, &Whose::of("tr"), &wanted, today, NOW))
                .await,
        );
    }

    // Fiche : position et historique d'une action, d'un ETF et d'une crypto
    for (name, isin) in [("alpha", ALPHA), ("gamma", GAMMA), ("coin-one", COIN_ONE)] {
        let wanted = isin.to_owned();
        let stored = db
            .call(move |conn| read_stored(conn, &Whose::of("tr"), &wanted))
            .await
            .unwrap();
        shots.json(
            &format!("fiche-position-{name}"),
            Ok::<_, AppError>(sheet_position(&stored.entries, isin, &prices)),
        );
        shots.json(
            &format!("fiche-historique-{name}"),
            Ok::<_, AppError>(history_lines(&stored.history)),
        );
    }

    // Claude
    let errors = ErrorLog::new(db.clone(), || {});
    let market = Market::new(db.clone(), errors).unwrap();
    for (name, isin) in [("alpha", ALPHA), ("gamma", GAMMA), ("coin-one", COIN_ONE)] {
        let context =
            instrument_context(&db, &Whose::of("tr"), &market, &prices, isin, today).await;
        shots.json(
            &format!("claude-instrument-{name}"),
            context.map(|context| context.json),
        );
    }
    shots.json(
        "claude-brief",
        brief_context(&db, &Whose::of("tr"), &prices, today, NOW).await,
    );
    let env = Env {
        db: &db,
        whose: Whose::of("tr"),
        market: &market,
        prices: &prices,
    };
    for kind in ["ALL", "BUY", "SELL", "DIVIDEND", "INTEREST"] {
        let answer = tools::run(
            &env,
            tools::TRANSACTIONS,
            &json!({ "isin": "", "from": "", "to": "", "kind": kind }),
            today,
            NOW,
        )
        .await;
        shots.json(
            &format!("claude-operations-{kind}"),
            answer.map_err(AppError::Invalid),
        );
    }

    // Synchronisation : les écarts de quantité, à trois heures fixes (le délai de grâce est de
    // deux heures). Cela écrit dans les réglages : à faire en dernier.
    let mut messages = Vec::new();
    for at in [NOW, NOW + 7_201, NOW + 7_300] {
        messages.push(db.call(move |conn| quantity_gaps(conn, at)).await.unwrap());
    }
    shots.json("synchronisation-ecarts", Ok::<_, AppError>(messages));

    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    shots.finish();
}

// ---- Valeur par connexion (PLAN-8 § 7.1) ---------------------------------------------------

fn sessions_of(
    state: crate::state::ConnectionState,
) -> HashMap<String, crate::views::connexions::SessionFacts> {
    HashMap::from([(
        "tr".to_owned(),
        crate::views::connexions::SessionFacts {
            state,
            credentials: true,
        },
    )])
}

// ---- La photographie d'IG (PLAN-9 lot 103) ------------------------------------------------

/// Les réponses du serveur IG fictif quand le compte a bougé.
fn ig_accounts(gain: f64) -> crate::ig::faux_serveur::Reply {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ig-samples/accounts.json");
    let mut accounts: Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    accounts["accounts"][0]["balance"]["profitLoss"] = gain.into();
    crate::ig::faux_serveur::Reply::json(200, &accounts.to_string())
}

fn ig_markets(bid: f64, offer: f64) -> crate::ig::faux_serveur::Reply {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ig-samples/markets.json");
    let mut markets: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    markets["marketDetails"][0]["snapshot"]["bid"] = bid.into();
    markets["marketDetails"][0]["snapshot"]["offer"] = offer.into();
    crate::ig::faux_serveur::Reply::json(200, &markets.to_string())
}

/// La base figée avec, en plus, la connexion à IG lue sur le serveur fictif : une lecture la
/// veille au soir, une lecture complète, puis deux rafraîchissements dans la journée. Rien ne
/// touche au réseau, au coffre ni à l'horloge.
async fn base_with_ig() -> (Db, PathBuf, crate::ig::faux_serveur::FauxServeur) {
    use crate::broker::ig::Ig;
    use crate::db::connections;
    use crate::ig::faux_serveur::FauxServeur;
    use crate::ig::{Credentials, IgClient, Settings};
    use crate::sync::leverage::{read_once, refresh_prices, Reading, Refresh};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (db, path) = open_frozen();
    db.call(|conn| connections::ensure(conn, "ig", "IG", "IG", "DEMO", 1))
        .await
        .unwrap();
    let server = FauxServeur::standard().await;
    let client = IgClient::with_settings(
        reqwest::Client::builder().no_proxy().build().unwrap(),
        &server.url,
        Credentials {
            api_key: "CLE-FICTIVE".into(),
            identifier: "identifiant-fictif".into(),
            password: "mot-de-passe-fictif".into(),
            account: None,
        },
        Settings {
            calls_per_minute: 1000,
            quota_wait: std::time::Duration::from_millis(1),
        },
    );
    let reading = Reading {
        errors: ErrorLog::new(db.clone(), || {}),
        db: db.clone(),
        connection: "ig".into(),
        emit: crate::sync::silent(),
    };
    let ig = Ig { client: &client };
    // La veille à 20 h, puis aujourd'hui à 9 h 30 et à 14 h (heure de Paris).
    let last_night = NOW - 18 * 3600;
    assert_eq!(
        read_once(&reading, ig, last_night).await,
        crate::sync::leverage::Outcome::Complete
    );
    server.route("GET", "/markets", vec![ig_markets(7_610.0, 7_611.0)]);
    server.route("GET", "/accounts", vec![ig_accounts(228.0)]);
    assert_eq!(
        refresh_prices(&reading, ig, NOW - 4 * 3600 - 1800).await,
        Refresh::Done
    );
    server.route("GET", "/markets", vec![ig_markets(7_620.0, 7_621.0)]);
    server.route("GET", "/accounts", vec![ig_accounts(248.0)]);
    assert_eq!(refresh_prices(&reading, ig, NOW).await, Refresh::Done);
    (db, path, server)
}

/// Ce que l'étape 9 montre d'un compte à levier, à une date fixe : le total général et le détail
/// par connexion, la carte, le compte et ses positions, la courbe du jour. Les réponses de
/// l'ancienne photographie ne bougent pas : celle-ci vit à côté.
#[tokio::test]
async fn photographie_d_ig() {
    use crate::state::ConnectionState;
    use crate::views::connexions::{connections_at, SessionFacts};
    let (db, path, _server) = base_with_ig().await;
    let prices = price_board();
    let mut shots = Shots::in_folder(folder_ig());

    let mut sessions = sessions_of(ConnectionState::Connected);
    sessions.insert(
        "ig".to_owned(),
        SessionFacts {
            state: ConnectionState::Connected,
            credentials: true,
        },
    );
    shots.json(
        "connexions",
        connections_at(&db, &prices, &sessions, true, NOW).await,
    );
    shots.json(
        "levier-ig",
        crate::views::leverage::leverage_at(&db, "ig").await,
    );
    for scope in ["ALL", "CTO"] {
        shots.json(
            &format!("resume-{scope}"),
            portfolio_summary_at(&db, &Whose::of("tr"), &prices, scope, today(), NOW).await,
        );
    }
    let entries = db
        .call(|conn| read_entries(conn, &Whose::of("tr")))
        .await
        .unwrap();
    shots.json(
        "courbe-du-jour",
        Ok::<_, AppError>(crate::commands::day_points(
            &entries,
            &day_history(),
            &prices,
            today(),
            NOW,
        )),
    );
    shots.finish();
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Sur la base figée migrée, la valeur des connexions est le total du portefeuille.
#[tokio::test]
async fn la_valeur_des_connexions_est_le_total_du_portefeuille() {
    use crate::state::ConnectionState;
    use crate::views::connexions::connections_at;
    let (db, path) = open_frozen();
    let prices = price_board();
    let total = portfolio_summary_at(&db, &Whose::Every, &prices, "ALL", today(), NOW)
        .await
        .unwrap()
        .total;
    let sessions = sessions_of(ConnectionState::Connected);
    let view = connections_at(&db, &prices, &sessions, true, NOW)
        .await
        .unwrap();
    let sum: f64 = view.connections.iter().filter_map(|c| c.value).sum();
    assert!(total > 0.0);
    assert!(
        (sum - total).abs() < 0.005,
        "connexions : {sum}, portefeuille : {total}"
    );
    assert_eq!(view.connections.len(), 1);
    assert_eq!(view.connections[0].accounts, ["PEA", "CTO", "Crypto"]);
    assert!(
        !view.connections[0].value_is_close,
        "tous les cours sont en direct"
    );

    // Sans cours en direct, ce sont les dernières clôtures, et la carte le dit.
    let closes = connections_at(&db, &PriceBoard::default(), &sessions, false, NOW)
        .await
        .unwrap();
    assert!(closes.connections[0].value_is_close);
    let closes_total = portfolio_summary_at(
        &db,
        &Whose::Every,
        &PriceBoard::default(),
        "ALL",
        today(),
        NOW,
    )
    .await
    .unwrap()
    .total;
    let value = closes.connections[0].value.unwrap();
    assert!((value - closes_total).abs() < 0.005);

    // Le mode discret retire la valeur, pas la carte.
    db.call(|conn| repo::setting_set(conn, "ui.discret", "1"))
        .await
        .unwrap();
    let hidden = connections_at(&db, &prices, &sessions, true, NOW)
        .await
        .unwrap();
    assert_eq!(hidden.connections[0].value, None);
    assert_eq!(
        serde_json::to_value(&hidden.connections[0])
            .unwrap()
            .get("value"),
        None
    );
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Le gain du jour de chaque onglet (PLAN-12 D4) : celui de ses seuls comptes. Trade Republic dit
/// le chiffre de sa barre, avec ou sans autre courtier ; IG, la variation de son capital.
#[tokio::test]
async fn chaque_onglet_dit_le_gain_du_jour_de_son_seul_courtier() {
    use crate::views::brokers_day::brokers_day_at;
    let prices = price_board();
    let days = |db: &Db| {
        let db = db.clone();
        async move {
            serde_json::to_value(
                brokers_day_at(&db, &price_board(), today(), NOW)
                    .await
                    .unwrap(),
            )
            .unwrap()
        }
    };
    let (alone, alone_path) = open_frozen();
    let before = days(&alone).await;
    let bar = portfolio_summary_at(&alone, &Whose::of("tr"), &prices, "ALL", today(), NOW)
        .await
        .unwrap();
    assert_eq!(before[0]["connection"], "tr");
    assert_eq!(before[0]["gain"].as_f64().unwrap(), bar.today.gain);
    assert_eq!(before[0]["curve"], json!([]));

    let (db, path, _server) = base_with_ig().await;
    // Un troisième courtier, comptant, qui détient le même titre.
    db.call(|conn| {
        conn.execute_batch(
            "INSERT INTO connections(id, broker, label, environment)
               VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
               VALUES('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
               SELECT 'xtb:1', isin, 40, synced_at, 'xtb' FROM broker_positions
               WHERE qty > 0 LIMIT 1;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let all = days(&db).await;
    let of = |id: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|day| day["connection"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(of("tr"), before[0]);
    assert!(of("xtb").is_object());
    let ig = of("ig");
    let curve = ig["curve"].as_array().unwrap();
    assert_eq!(curve.last().unwrap()["gain"], ig["gain"]);
    assert!(ig["gain"].as_f64().unwrap().abs() > 0.0);
    // Rien lu aujourd'hui : pas de gain, plutôt que zéro.
    let tomorrow = brokers_day_at(&db, &prices, today().succ_opt().unwrap(), NOW + 86_400)
        .await
        .unwrap();
    let tomorrow = serde_json::to_value(tomorrow).unwrap();
    let ig = tomorrow
        .as_array()
        .unwrap()
        .iter()
        .find(|day| day["connection"] == "ig")
        .unwrap();
    assert!(ig.get("gain").is_none());
    drop((alone, db));
    for path in [alone_path, path] {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}

/// Avec la connexion fictive, chaque valeur ne compte que ses comptes comptants.
#[tokio::test]
async fn chaque_connexion_ne_compte_que_ses_comptes_comptants() {
    use crate::broker::fictif::{CONNECTION, FICTIF};
    use crate::broker::{account_id, Access};
    use crate::state::ConnectionState;
    use crate::views::connexions::connections_at;
    let (db, path) = open_frozen();
    db.call(|conn| {
        conn.execute(
            "INSERT INTO connections(id, broker, label, environment)
             VALUES(?1, ?2, 'Fictif', 'DEMO')",
            [CONNECTION, FICTIF],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let access = Access::Fictif(crate::broker::fictif::Fictif);
    let read = access.accounts().await.unwrap();
    let accounts = read.accounts.clone();
    db.call(move |conn| {
        for account in &accounts {
            repo::account_save(conn, CONNECTION, account)?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let mut known = Vec::new();
    for (id, kind) in db
        .call(|conn| repo::accounts_of(conn, CONNECTION))
        .await
        .unwrap()
    {
        known.push(crate::broker::model::KnownAccount {
            external_id: id,
            kind: crate::broker::model::AccountKind::of(&kind).unwrap(),
        });
    }
    for account in &known {
        let holdings = access.positions(account).await.unwrap();
        crate::sync::store_holdings(&db, CONNECTION, holdings, NOW, &crate::sync::silent())
            .await
            .unwrap();
    }
    let prices = price_board();
    let mut sessions = sessions_of(ConnectionState::Connected);
    sessions.insert(
        CONNECTION.to_owned(),
        crate::views::connexions::SessionFacts {
            state: ConnectionState::Connected,
            credentials: true,
        },
    );
    let view = connections_at(&db, &prices, &sessions, true, NOW)
        .await
        .unwrap();
    assert_eq!(view.connections.len(), 2);
    let entries = db
        .call(|conn| read_entries(conn, &Whose::Every))
        .await
        .unwrap();
    let cash = account_id(CONNECTION, crate::broker::fictif::CASH_ACCOUNT);
    for card in &view.connections {
        let expected: f64 = entries
            .iter()
            .filter(|entry| entry.connection_id == card.id)
            .map(|entry| entry.value(&prices))
            .sum();
        assert!(
            (card.value.unwrap() - expected).abs() < 0.005,
            "{}",
            card.id
        );
    }
    // Les calculs ne voient que le compte comptant du courtier fictif.
    assert!(entries
        .iter()
        .filter(|entry| entry.connection_id == CONNECTION)
        .all(|entry| !entry.isin.is_empty()));
    let leveraged = account_id(CONNECTION, crate::broker::fictif::LEVERAGED_ACCOUNT);
    let held: Vec<String> = db
        .call(|conn| {
            Ok(repo::held(conn, &Whose::Every)?
                .into_iter()
                .map(|row| row.account_id)
                .collect())
        })
        .await
        .unwrap();
    assert!(held.contains(&cash));
    assert!(!held.contains(&leveraged));
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

// ---- La photographie de XTB (PLAN-11 lot 113) ----------------------------------------------

const MSFT: &str = "US5949181045";
const AIRBUS: &str = "NL0000235190";
const WORLD: &str = "IE00B4L5Y983";

/// La base figée avec, en plus, l'échantillon inventé `complet.xlsx` importé comme un CTO, des
/// clôtures de marché écrites à la main et rien d'autre : ni réseau, ni fichier réel.
async fn base_with_xtb() -> (Db, PathBuf) {
    let file = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/xtb-samples/complet.xlsx"),
    )
    .expect("complet.xlsx");
    let (db, path) = open_frozen();
    db.call(move |conn| {
        let choices =
            [("MSFT.US", MSFT), ("AIR.FR", AIRBUS), ("EUNL.DE", WORLD)].map(|(code, isin)| {
                crate::xtb::matching::Choice {
                    code: code.into(),
                    isin: isin.into(),
                    name: None,
                }
            });
        crate::xtb::import::commit(conn, &file, Some("CTO"), &choices, NOW - 86_400)?;
        for (isin, first) in [(MSFT, 380.0), (AIRBUS, 160.0), (WORLD, 95.0)] {
            let closes: Vec<(NaiveDate, f64)> = NaiveDate::from_ymd_opt(2025, 1, 1)
                .unwrap()
                .iter_days()
                .take_while(|day| *day < today())
                .step_by(7)
                .enumerate()
                .map(|(week, day)| (day, first + week as f64 * 0.5))
                .collect();
            crate::db::quotes::save(conn, isin, "ESSAI", &closes)?;
        }
        Ok(())
    })
    .await
    .expect("import de l'échantillon");
    (db, path)
}

/// Les pages d'un courtier lu par fichier, sur ses seules opérations.
#[tokio::test]
async fn photographie_de_xtb() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (db, path) = base_with_xtb().await;
    let prices = price_board();
    prices.update(MSFT, live(430.0, 428.0));
    prices.update(AIRBUS, live(208.0, 207.0));
    prices.update(WORLD, live(145.0, 144.2));
    let whose = Whose::of("xtb");
    let today = today();
    let mut shots = Shots::in_folder(folder_xtb());

    for scope in ["ALL", "CTO"] {
        shots.json(
            &format!("marches-resume-{scope}"),
            portfolio_summary_at(&db, &whose, &prices, scope, today, NOW).await,
        );
    }
    for (name, isin) in [("msft", MSFT), ("airbus", AIRBUS), ("world", WORLD)] {
        shots.json(
            &format!("marches-position-{name}"),
            position_detail_at(&db, &whose, &prices, isin, today, NOW).await,
        );
    }
    let benchmark = candles_of(&db, "YAHOO", "EUNL.DE").await;
    for year in [2025, 2026] {
        shots.json(
            &format!("bilan-{year}"),
            bilan_at(&db, &whose, &prices, "ALL", year, today, NOW).await,
        );
        shots.json(
            &format!("fiscalite-calcul-{year}"),
            fiscalite::compute(&db, &whose, &prices, year, today).await,
        );
        shots.json(
            &format!("fiscalite-ecran-{year}"),
            fiscalite::screen(&db, &whose, &prices, year, today).await,
        );
    }
    shots.json(
        "bilan-reference",
        benchmark_at(&db, &whose, "ALL", "MSCI World", &benchmark, today).await,
    );
    shots.json(
        "frais",
        frais::fees_at(
            &db, &whose, &prices, "ALL", 10, 5.0, 100.0, true, today, NOW,
        )
        .await,
    );
    for axis in AXES {
        shots.json(
            &format!("cible-{axis}"),
            target_at(&db, &whose, &prices, "ALL", axis, today).await,
        );
    }
    shots.json(
        "tableau-de-bord",
        db.call(move |conn| briefing::read(conn, &Whose::of("xtb"), "ALL", today, NOW))
            .await,
    );
    shots.json(
        "claude-brief",
        brief_context(&db, &whose, &prices, today, NOW).await,
    );
    shots.finish();
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

fn folder_xtb() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/photographie/attendu-xtb")
}

// ---- La photographie de Linxea (PLAN-14 lot 145) --------------------------------------------

/// Les échantillons inventés d'une assurance vie : deux relevés de situation, sans cours puis
/// avec, et deux contrats.
#[tokio::test]
async fn photographie_de_linxea() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut shots = Shots::in_folder(folder.join("tests/photographie/attendu-linxea"));
    let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let now = NOW + 10 * 86_400;
    let sample = |name: &str| {
        std::fs::read(folder.join("../docs/linxea-samples").join(name)).expect("échantillon")
    };

    let db = Db::open_in_memory().unwrap();
    let (before, last) = (sample("avant.pdf"), sample("releve.pdf"));
    let (seen, plain, priced) = db
        .call(move |conn| {
            use crate::linxea::import;
            import::commit(conn, &before, now, today)?;
            let seen = import::preview(conn, &last, today)?;
            import::commit(conn, &last, now, today)?;
            let plain = insurance_of(conn, "linxea")?;
            // Un cours qui s'accorde le jour d'un versement, puis d'autres jours.
            let closes = [
                (6, 15, 100.2),
                (12, 1, 107.2),
                (12, 24, 110.9),
                (12, 28, 111.5),
            ]
            .map(|(month, day, close)| (NaiveDate::from_ymd_opt(2026, month, day).unwrap(), close));
            crate::db::quotes::save(conn, WORLD, "ESSAI", &closes)?;
            Ok((seen, plain, insurance_of(conn, "linxea")?))
        })
        .await
        .unwrap();
    shots.json("apercu", Ok(seen));
    shots.json("contrat-sans-cours", Ok(plain));
    shots.json("contrat", Ok(priced));

    let db = Db::open_in_memory().unwrap();
    let (first, second) = (sample("releve.pdf"), sample("autre-contrat.pdf"));
    let view = db
        .call(move |conn| {
            crate::linxea::import::commit(conn, &first, now, today)?;
            crate::linxea::import::commit(conn, &second, now, today)?;
            insurance_of(conn, "linxea")
        })
        .await;
    shots.json("deux-contrats", view);
    shots.finish();
}

/// `cargo test --release mesures_linxea -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "mesure"]
async fn mesures_linxea() {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| {
        crate::db::connections::ensure(conn, "linxea", "LINXEA", "Linxea", "LIVE", NOW)?;
        let contract = contracts::contract_save(conn, "linxea", "10000002", "Contrat inventé")?;
        let isins: Vec<String> = (0..12).map(|i| format!("XX{i:010}")).collect();
        let days = |step: usize| {
            NaiveDate::from_ymd_opt(2022, 1, 3)
                .unwrap()
                .iter_days()
                .take_while(|day| *day < today())
                .step_by(step)
        };
        for day in days(30) {
            let lines = isins.iter().map(|isin| insured_line(isin, 40.0, 10.0, day));
            let statement = contracts::Statement {
                day,
                lines: lines.collect(),
            };
            contracts::statement_save(conn, contract, &statement, NOW)?;
        }
        let closes: Vec<(NaiveDate, f64)> = days(1).map(|day| (day, 10.0)).collect();
        for isin in &isins {
            crate::db::quotes::save(conn, isin, "ESSAI", &closes)?;
        }
        println!(
            "{} relevés, 12 supports, {} clôtures chacun",
            days(30).count(),
            closes.len()
        );
        let mut spent: Vec<f64> = (0..40)
            .map(|_| {
                let start = std::time::Instant::now();
                assert!(insurance_of(conn, "linxea").unwrap().is_some());
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        spent.sort_by(f64::total_cmp);
        println!(
            "insurance_view : médiane {:.1} ms, 95e centile {:.1} ms",
            spent[20], spent[37]
        );
        Ok(())
    })
    .await
    .unwrap();
}

// ---- Base de démonstration (PLAN-8 lot 89) ------------------------------------------------

/// Écrit `mon-suivi.db` dans le dossier `VIGIE_DEMO_DIR` : la base v8 figée, migrée, avec une
/// connexion `tr` dont la dernière synchronisation date du 15/12/2026 à 18:02 (heure de Paris).
/// Elle sert aux essais d'écran, avec `VIGIE_DATA_DIR` et le coffre d'essai. Ignoré par défaut :
///
/// `VIGIE_DEMO_DIR=<dossier> cargo test ecrire_base_demo -- --ignored`
#[tokio::test]
#[ignore = "écrit une base de démonstration : VIGIE_DEMO_DIR=<dossier>"]
async fn ecrire_base_demo() {
    use chrono::TimeZone;
    use chrono_tz::Europe::Paris;
    let folder = std::env::var_os("VIGIE_DEMO_DIR").expect("VIGIE_DEMO_DIR n'est pas défini");
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder).expect("dossier de démonstration");
    let path = folder.join("mon-suivi.db");
    assert!(
        !path.exists(),
        "{} existe déjà : choisir un dossier vide",
        path.display()
    );
    {
        let conn = Connection::open(&path).expect("base de démonstration");
        conn.execute_batch(BASE).expect("base_v8.sql");
    }
    let synced = Paris
        .with_ymd_and_hms(2026, 12, 15, 18, 2, 0)
        .unwrap()
        .timestamp();
    let db = Db::open(&path).expect("migration de la base de démonstration");
    db.call(move |conn| crate::db::connections::mark_synced(conn, "tr", synced))
        .await
        .expect("connexion tr");
    println!("Base de démonstration : {}", path.display());
}
