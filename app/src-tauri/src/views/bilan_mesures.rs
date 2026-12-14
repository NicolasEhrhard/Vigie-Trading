//! Timings on an invented portfolio (PLAN-5 § 7.2): 100 lines, 10 000 movements, 30 funds
//! of 1 000 lines and five years of daily prices. Run in release mode:
//! `cargo test --release mesures_etape5 -- --ignored --nocapture`.

use std::time::Instant;

use super::*;
use crate::commands::read_entries;
use crate::db::Db;
use crate::market::candles::Candle;
use crate::tr::export::Operation;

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
    let operations: Vec<Operation> = (0..MOVEMENTS)
        .map(|index| {
            let line = index % LINES;
            // Older first; one sale of a single share for four purchases.
            let ts = end - (MOVEMENTS - index) as i64 * (DAYS * 86_400 / MOVEMENTS as i64);
            let kind = if index / LINES % 5 == 4 {
                Kind::Sell
            } else {
                Kind::Buy
            };
            Operation {
                id: format!("demo-{index}"),
                account_id: "DEMO".into(),
                ts,
                kind,
                tr_type: "TRADE".into(),
                isin: Some(isin(line)),
                symbol: None,
                shares: Some(1.0),
                price: Some(100.0),
                amount: 100.0,
                fee: 1.0,
                tax: 0.0,
                raw: "{}".into(),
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
    use crate::domain::scenarios::{self, Case};
    use crate::domain::stress::{self, Composition, Exposure, Nature, Part};
    let case = |price, probability_bp| Case {
        price: Some(price),
        eps: None,
        multiple: None,
        probability_bp,
        reason: None,
    };
    let cases = [case(80.0, 2_000), case(120.0, 5_000), case(150.0, 3_000)];
    let (median, p95) = timed(|| {
        std::hint::black_box(scenarios::evaluate(&cases, 100.0).unwrap());
    });
    println!("aperçu des scénarios : médiane {median:.3} ms, 95e centile {p95:.3} ms");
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
    let request = stress::Request {
        rules: vec![
            stress::Rule {
                target: stress::Target::All,
                change_pct: -15.0,
            },
            stress::Rule {
                target: stress::Target::Issuer(isin(FUNDS + 1)),
                change_pct: -30.0,
            },
        ],
        ..Default::default()
    };
    let (median, p95) = timed(|| {
        std::hint::black_box(stress::preview(&positions, &request).unwrap());
    });
    println!("choc en mémoire : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    let (median, p95) = timed(|| {
        std::hint::black_box(stress::exposure(&positions));
    });
    println!("exposition : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    for position in positions.iter().take(FUNDS) {
        let composition = position.composition.as_ref().unwrap();
        crate::db::funds::save(conn, &position.isin, composition, 1).unwrap();
    }
    // What a shock reads before computing: the lines, what is known of each and the files.
    let (median, p95) = timed(|| {
        let entries = read_entries(conn).unwrap();
        std::hint::black_box(read_metas(conn, &entries).unwrap().len());
        for entry in &entries {
            std::hint::black_box(crate::db::funds::at(conn, &entry.isin, today).unwrap());
        }
    });
    println!("lecture avant un choc : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    let (median, p95) = timed(|| {
        std::hint::black_box(crate::views::bilan::portfolio_returns(conn, "ALL", today).unwrap());
    });
    println!("rendements du portefeuille : médiane {median:.1} ms, 95e centile {p95:.1} ms");
    let now = perf::end_of_day(today);
    let (median, p95) = timed(|| {
        std::hint::black_box(crate::views::briefing::read(conn, "ALL", today, now).unwrap());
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
            let entries = read_entries(conn).unwrap();
            let known = read_known(conn, &entries, ALL_ACCOUNTS, today).unwrap();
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
