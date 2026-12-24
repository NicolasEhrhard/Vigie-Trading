//! Timings on an invented portfolio (PLAN-5 § 7.2): 100 lines, 10 000 movements, 30 funds
//! of 1 000 lines and five years of daily prices. Run in release mode:
//! `cargo test --release mesures_etape5 -- --ignored --nocapture`.

use std::time::Instant;

use super::*;
use crate::broker::model::BrokerOperation;
use crate::commands::read_entries;
use crate::db::repo::Whose;
use crate::db::Db;
use crate::market::candles::Candle;

pub(crate) const LINES: usize = 100;
pub(crate) const FUNDS: usize = 30;
const MOVEMENTS: usize = 10_000;
const DAYS: i64 = 5 * 365;
const FUND_LINES: usize = 1_000;
const RUNS: usize = 20;

pub(crate) fn isin(line: usize) -> String {
    format!("XX{line:010}")
}

fn symbol(line: usize) -> String {
    format!("DEMO{line}.PA")
}

/// The invented portfolio: the first `FUNDS` lines are funds, the others companies.
pub(crate) fn fill(conn: &mut rusqlite::Connection, today: NaiveDate) -> Result<(), AppError> {
    repo::account_upsert(conn, "DEMO", "CTO", "Démonstration")?;
    let end = perf::end_of_day(today) - 86_400;
    for line in 0..LINES {
        let key = isin(line);
        let kind = if line < FUNDS { "ETF" } else { "STOCK" };
        repo::instrument_seed(conn, &key, &format!("Titre fictif {line}"), kind)?;
        repo::sources_replace(
            conn,
            &key,
            &[repo::SourceRow {
                source: YAHOO.into(),
                symbol: symbol(line),
                exch_code: None,
                label: "Place fictive".into(),
                currency: Some("EUR".into()),
                rank: 0,
            }],
        )?;
        let candles: Vec<Candle> = (0..DAYS)
            .map(|day| {
                let price = 100.0 + ((day + line as i64) % 37) as f64;
                Candle {
                    t: end - (DAYS - day) * 86_400,
                    o: price,
                    h: price + 1.0,
                    l: price - 1.0,
                    c: price,
                    v: 1_000.0,
                }
            })
            .collect();
        repo::candles_store(conn, YAHOO, &symbol(line), "1d", None, &candles, None, end)?;
        if line < FUNDS {
            let holdings: Vec<String> = (0..FUND_LINES)
                .map(|part| {
                    format!(
                        r#"{{"symbol":"C{part}","holdingName":"Composant {part}","holdingPercent":{{"raw":0.0009}}}}"#
                    )
                })
                .collect();
            let json = format!(
                r#"{{"quoteSummary":{{"result":[{{"topHoldings":{{"holdings":[{}]}}}}]}}}}"#,
                holdings.join(",")
            );
            repo::market_document_save(conn, YAHOO, &symbol(line), fundamentals::FUND, &json, end)?;
        }
    }
    let operations: Vec<BrokerOperation> = (0..MOVEMENTS)
        .map(|index| {
            let line = index % LINES;
            // Older first; one sale of a single share for four purchases.
            let ts = end - (MOVEMENTS - index) as i64 * (DAYS * 86_400 / MOVEMENTS as i64);
            let kind = if index / LINES % 5 == 4 {
                Kind::Sell
            } else {
                Kind::Buy
            };
            BrokerOperation {
                quantity: Some(1.0),
                price: Some(100.0),
                amount: 100.0,
                fee: 1.0,
                ..BrokerOperation::sample(&format!("demo-{index}"), "DEMO", ts, kind, "TRADE")
                    .on(Some(&isin(line)))
            }
        })
        .collect();
    repo::transactions_upsert(conn, &operations)?;
    let positions: Vec<(String, String, f64)> = (0..LINES)
        .map(|line| ("DEMO".to_owned(), isin(line), 60.0))
        .collect();
    repo::positions_replace(conn, &["DEMO".to_owned()], &positions, end)?;
    Ok(())
}

/// The local views of step 5 on the same portfolio, with thirty compositions of 1 000 lines.
fn measure_step5(conn: &mut rusqlite::Connection, today: NaiveDate) {
    use crate::domain::stress::{self, Composition, Exposure, Nature, Part};
    let positions: Vec<stress::Position> = (0..LINES)
        .map(|line| stress::Position {
            isin: isin(line),
            name: format!("Titre fictif {line}"),
            class: if line < FUNDS {
                stress::Class::Fund
            } else {
                stress::Class::Stock
            },
            value: Some(1_000.0),
            sector: None,
            composition: (line < FUNDS).then(|| Composition {
                source: "fictif".into(),
                as_of: Some(today),
                exposure: Exposure::Physical,
                parts: (0..FUND_LINES)
                    .map(|part| Part {
                        isin: Some(isin(FUNDS + part % 700)),
                        issuer: None,
                        name: format!("Composant {part}"),
                        weight: 0.0009,
                        nature: Nature::Equity,
                        sector: Some(format!("Secteur {}", part % 11)),
                    })
                    .collect(),
            }),
            fund_sectors: Vec::new(),
            synthetic: false,
        })
        .collect();
    let (median, p95) = timed(|| {
        std::hint::black_box(stress::exposure(&positions));
    });
    println!("exposition : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    let now = perf::end_of_day(today);
    let (median, p95) = timed(|| {
        std::hint::black_box(
            crate::views::briefing::read(conn, &Whose::Every, "ALL", today, now).unwrap(),
        );
    });
    println!(
        "synthèse depuis la dernière visite : médiane {median:.1} ms, 95e centile {p95:.1} ms"
    );
}

/// Median and 95th percentile of `RUNS` runs after a first one, in milliseconds.
pub(crate) fn timed(mut run: impl FnMut()) -> (f64, f64) {
    run();
    let mut times: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1_000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (
        (times[RUNS / 2 - 1] + times[RUNS / 2]) / 2.0,
        times[RUNS * 95 / 100 - 1],
    )
}

#[tokio::test]
#[ignore = "a measure, not a test"]
async fn mesures_etape5() {
    let path = std::env::temp_dir().join(format!("vigie-mesures-{}.db", std::process::id()));
    let db = Db::open(&path).unwrap();
    let today: NaiveDate = "2026-12-14".parse().unwrap();
    db.call(move |conn| {
        fill(conn, today)?;
        let now = perf::end_of_day(today);
        let (median, p95) = timed(|| {
            let entries = read_entries(conn, &Whose::Every).unwrap();
            let known = read_known(conn, &Whose::Every, &entries, ALL_ACCOUNTS, today).unwrap();
            let view = build(
                entries,
                &known,
                ALL_ACCOUNTS,
                2026,
                &PriceBoard::default(),
                today,
                now,
            );
            std::hint::black_box(serde_json::to_string(&view).unwrap());
        });
        println!("bilan_get : médiane {median:.1} ms, 95e centile {p95:.1} ms");
        measure_step5(conn, today);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    })
    .await
    .unwrap();
    println!(
        "taille SQLite : {:.1} Mo",
        std::fs::metadata(&path).unwrap().len() as f64 / 1_048_576.0
    );
    let _ = std::fs::remove_file(&path);
}

/// The measures of step 7 (PLAN-7 § 7.2), on the same portfolio:
/// `cargo test --release mesures_etape7 -- --ignored --nocapture`.
///
/// `VIGIE_MESURES_V8` names a file. If it exists, it is a copy of the portfolio saved in
/// version 8: opening it measures the migration to the current version. If it does not, the
/// portfolio is written there, to be kept for the next step.
#[tokio::test]
#[ignore = "a measure, not a test"]
async fn mesures_etape7() {
    use crate::broker::model::{AccountKind, KnownAccount};
    use crate::broker::trade_republic::parse_csv;
    let today: NaiveDate = "2026-12-14".parse().unwrap();
    let work = std::env::temp_dir().join(format!("vigie-mesures7-{}.db", std::process::id()));
    let saved = std::env::var_os("VIGIE_MESURES_V8").map(std::path::PathBuf::from);
    match saved.as_ref().filter(|path| path.exists()) {
        Some(path) => {
            std::fs::copy(path, &work).unwrap();
            let start = Instant::now();
            let db = Db::open(&work).unwrap();
            println!(
                "ouverture de la copie v8 (migration comprise) : {:.1} ms",
                start.elapsed().as_secs_f64() * 1_000.0
            );
            drop(db);
        }
        None => {
            let db = Db::open(&work).unwrap();
            db.call(move |conn| {
                fill(conn, today)?;
                conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
                Ok(())
            })
            .await
            .unwrap();
            drop(db);
            if let Some(path) = &saved {
                std::fs::copy(&work, path).unwrap();
                println!("jeu enregistré : {}", path.display());
            }
            // Opening a base already at the current version: the cost without a migration.
            let (median, p95) = timed(|| {
                std::hint::black_box(Db::open(&work).unwrap());
            });
            println!("ouverture sans migration : médiane {median:.1} ms, 95e centile {p95:.1} ms");
        }
    }
    let db = Db::open(&work).unwrap();
    let now = perf::end_of_day(today);
    // The first reading, then the usual ones.
    let bilan = |db: &Db| {
        let db = db.clone();
        async move {
            let view = bilan_at(
                &db,
                &Whose::Every,
                &PriceBoard::default(),
                ALL_ACCOUNTS,
                2026,
                today,
                now,
            )
            .await
            .unwrap();
            std::hint::black_box(serde_json::to_string(&view).unwrap());
        }
    };
    let start = Instant::now();
    bilan(&db).await;
    println!(
        "bilan_get, première lecture : {:.1} ms",
        start.elapsed().as_secs_f64() * 1_000.0
    );
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        bilan(&db).await;
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "bilan_get : médiane {:.1} ms, 95e centile {:.1} ms",
        (times[RUNS / 2 - 1] + times[RUNS / 2]) / 2.0,
        times[RUNS * 95 / 100 - 1]
    );
    let prices = PriceBoard::default();
    let start = Instant::now();
    let first = fiscalite::compute(&db, &Whose::Every, &prices, 2026, today)
        .await
        .unwrap();
    std::hint::black_box(serde_json::to_string(&first).unwrap());
    println!(
        "fiscalité, première lecture : {:.1} ms",
        start.elapsed().as_secs_f64() * 1_000.0
    );
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let year = fiscalite::compute(&db, &Whose::Every, &prices, 2026, today)
            .await
            .unwrap();
        std::hint::black_box(serde_json::to_string(&year).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "fiscalité : médiane {:.1} ms, 95e centile {:.1} ms",
        (times[RUNS / 2 - 1] + times[RUNS / 2]) / 2.0,
        times[RUNS * 95 / 100 - 1]
    );

    // A full synchronisation of the operations, replayed from the sample of the repository:
    // reading the file, then writing the operations and the quantities.
    let csv = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tr-samples/export.csv"),
    )
    .unwrap();
    let ids = [
        KnownAccount {
            external_id: "SAMPLE-PEA".into(),
            kind: AccountKind::Pea,
        },
        KnownAccount {
            external_id: "SAMPLE-CTO".into(),
            kind: AccountKind::Cto,
        },
    ];
    let fresh = std::env::temp_dir().join(format!("vigie-mesures7b-{}.db", std::process::id()));
    let remove_fresh = || {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", fresh.display()));
        }
    };
    // The creation of an empty base alone (the schema and every migration), then the replay.
    let (median, p95) = timed(|| {
        remove_fresh();
        drop(Db::open(&fresh).unwrap());
    });
    println!("création d'une base vierge : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    let (median, p95) = timed(|| {
        remove_fresh();
        drop(Db::open(&fresh).unwrap());
        let parsed = parse_csv(&csv, &ids).unwrap();
        let mut conn = rusqlite::Connection::open(&fresh).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts(id, kind, label) VALUES('SAMPLE-PEA', 'PEA', 'PEA'),
               ('SAMPLE-CTO', 'CTO', 'CTO'), ('CRYPTO', 'CRYPTO', 'Crypto');",
        )
        .unwrap();
        repo::transactions_upsert(&mut conn, &parsed.operations).unwrap();
        std::hint::black_box(parsed.operations.len());
    });
    println!(
        "synchronisation des opérations rejouée (export.csv, lecture et écriture) : médiane {median:.1} ms, 95e centile {p95:.1} ms"
    );
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", work.display()));
    }
}

/// The measures of step 8 (PLAN-8 § 7.3), on the same portfolio:
/// `cargo test --release mesures_etape8 -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "a measure, not a test"]
async fn mesures_etape8() {
    use crate::state::ConnectionState;
    let today: NaiveDate = "2026-12-14".parse().unwrap();
    let path = std::env::temp_dir().join(format!("vigie-mesures8-{}.db", std::process::id()));
    let db = Db::open(&path).unwrap();
    db.call(move |conn| {
        fill(conn, today)?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    })
    .await
    .unwrap();
    let prices = PriceBoard::default();
    let sessions = std::collections::HashMap::from([(
        "tr".to_owned(),
        crate::views::connexions::SessionFacts {
            state: ConnectionState::Connected,
            credentials: true,
        },
    )]);
    let now = perf::end_of_day(today);
    let measure = |name: &str, times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        println!(
            "{name} : médiane {:.1} ms, 95e centile {:.1} ms",
            (times[RUNS / 2 - 1] + times[RUNS / 2]) / 2.0,
            times[RUNS * 95 / 100 - 1]
        );
    };
    // One reading first, then the usual ones.
    crate::views::connexions::connections_at(&db, &prices, &sessions, true, now)
        .await
        .unwrap();
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view = crate::views::connexions::connections_at(&db, &prices, &sessions, true, now)
            .await
            .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("connections_list", &mut times);
    for query in ["titre fictif", "Titre fictif 4", "xx0000000042"] {
        let mut times = Vec::new();
        let mut found = 0;
        for _ in 0..RUNS {
            let start = Instant::now();
            let hits = crate::commands::search_known(&db, &Whose::Every, &prices, query)
                .await
                .unwrap();
            found = hits.len();
            std::hint::black_box(serde_json::to_string(&hits).unwrap());
            times.push(start.elapsed().as_secs_f64() * 1_000.0);
        }
        measure(
            &format!("recherche locale « {query} » ({found} résultats)"),
            &mut times,
        );
    }
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// The measures of step 9 (PLAN-9 § 7.3), on the same portfolio with a connection to IG added:
/// `cargo test --release mesures_etape9 -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "a measure, not a test"]
async fn mesures_etape9() {
    use crate::db::connections;
    use crate::db::leverage::{self, LevAccount, LevBalance, LevInstrument, LevPosition, LevPrice};
    use crate::state::ConnectionState;
    let today: NaiveDate = "2026-12-14".parse().unwrap();
    let now = perf::end_of_day(today);
    let path = std::env::temp_dir().join(format!("vigie-mesures9-{}.db", std::process::id()));
    let db = Db::open(&path).unwrap();
    db.call(move |conn| {
        fill(conn, today)?;
        connections::ensure(conn, "ig", "IG", "IG", "DEMO", 1)?;
        let account = LevAccount {
            id: "ig:AAAAA".into(),
            connection_id: "ig".into(),
            external_id: "AAAAA".into(),
            kind: "SPREADBET".into(),
            label: "Spread bet".into(),
            currency: "EUR".into(),
        };
        leverage::upsert_account(conn, &account)?;
        leverage::upsert_instrument(
            conn,
            &LevInstrument {
                epic: "XX.D.FICTIF.A.IP".into(),
                name: "Marché fictif A".into(),
                kind: None,
                currency: None,
            },
            1,
        )?;
        leverage::upsert_price(
            conn,
            &LevPrice {
                epic: "XX.D.FICTIF.A.IP".into(),
                bid: Some(7_600.0),
                offer: Some(7_601.0),
                status: None,
                as_of: now,
                day_change: None,
            },
        )?;
        leverage::replace_positions(
            conn,
            "ig:AAAAA",
            &[LevPosition {
                account_id: "ig:AAAAA".into(),
                deal_id: "D1".into(),
                epic: "XX.D.FICTIF.A.IP".into(),
                direction: "BUY".into(),
                size: 2.0,
                open_level: 7_500.0,
                currency: "EUR".into(),
                contract_size: 1.0,
                opened_at: Some(now - 86_400),
                stop_level: None,
                limit_level: None,
            }],
        )?;
        // A reading a minute through the day: what a day of refreshes leaves.
        for minute in 0..600 {
            leverage::add_balance(
                conn,
                &LevBalance {
                    account_id: "ig:AAAAA".into(),
                    as_of: now - 36_000 + minute * 60,
                    balance: 10_000.0,
                    deposit: 1_250.0,
                    profit_loss: 200.0 + minute as f64 * 0.1,
                    available: 8_500.0,
                },
            )?;
        }
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    })
    .await
    .unwrap();
    let prices = PriceBoard::default();
    let facts = |state| crate::views::connexions::SessionFacts {
        state,
        credentials: true,
    };
    let sessions = std::collections::HashMap::from([
        ("tr".to_owned(), facts(ConnectionState::Connected)),
        ("ig".to_owned(), facts(ConnectionState::Connected)),
    ]);
    let measure = |name: &str, times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        println!(
            "{name} : médiane {:.1} ms, 95e centile {:.1} ms",
            (times[RUNS / 2 - 1] + times[RUNS / 2]) / 2.0,
            times[RUNS * 95 / 100 - 1]
        );
    };
    crate::views::connexions::connections_at(&db, &prices, &sessions, true, now)
        .await
        .unwrap();
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view = crate::views::connexions::connections_at(&db, &prices, &sessions, true, now)
            .await
            .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("connections_list, deux connexions", &mut times);
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view = crate::views::leverage::leverage_at(&db, "ig")
            .await
            .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("leverage_view", &mut times);
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view =
            crate::commands::portfolio_summary_at(&db, &Whose::Every, &prices, "ALL", today, now)
                .await
                .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("portfolio_summary ALL, avec IG et ses onglets", &mut times);
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view =
            crate::commands::portfolio_summary_at(&db, &Whose::Every, &prices, "CTO", today, now)
                .await
                .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("portfolio_summary CTO (sans IG)", &mut times);
    // Step 12 (PLAN-12 § 5): a third broker, with the same twenty titles, and one tab each.
    db.call(|conn| {
        conn.execute_batch(
            "INSERT INTO connections(id, broker, label, environment)
               VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
               VALUES('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
               SELECT 'xtb:1', isin, 40, max(synced_at), 'xtb' FROM broker_positions
               WHERE qty > 0 GROUP BY isin LIMIT 20;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let days = crate::views::brokers_day::brokers_day_at(&db, &prices, today, now)
            .await
            .unwrap();
        assert_eq!(days.len(), 3);
        std::hint::black_box(serde_json::to_string(&days).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("brokers_day, trois courtiers", &mut times);
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        let view = crate::views::connexions::connections_at(&db, &prices, &sessions, true, now)
            .await
            .unwrap();
        std::hint::black_box(serde_json::to_string(&view).unwrap());
        times.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    measure("connections_list, trois connexions", &mut times);
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
