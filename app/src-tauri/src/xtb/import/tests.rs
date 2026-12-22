use super::*;
use crate::db::Db;

const NOW: i64 = 1_760_000_000;

fn sample(name: &str) -> Vec<u8> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/xtb-samples");
    std::fs::read(folder.join(name)).unwrap()
}

fn choices() -> Vec<Choice> {
    [
        ("MSFT.US", "US5949181045"),
        ("AIR.FR", "NL0000235190"),
        ("EUNL.DE", "IE00B4L5Y983"),
    ]
    .map(|(code, isin)| Choice {
        code: code.into(),
        isin: isin.into(),
        name: None,
    })
    .to_vec()
}

/// Runs a test on an empty base.
async fn on_a_base(test: impl FnOnce(&mut Connection) + Send + 'static) {
    let db = Db::open_in_memory().unwrap();
    db.call(move |conn| {
        test(conn);
        Ok(())
    })
    .await
    .unwrap();
}

/// Everything the imports of XTB may write, to compare a base before and after.
fn written(conn: &Connection) -> Vec<String> {
    [
        "SELECT group_concat(id || ts || kind || flow || COALESCE(isin, '') || amount, '|') FROM transactions",
        "SELECT group_concat(account_id || isin || qty || synced_at, '|') FROM broker_positions",
        "SELECT group_concat(id || kind, '|') FROM accounts",
        "SELECT group_concat(id || label, '|') FROM connections",
        "SELECT group_concat(broker || code || isin, '|') FROM instrument_aliases",
        "SELECT group_concat(isin || name, '|') FROM instruments",
        "SELECT group_concat(period_from || period_to || added, '|') FROM file_imports",
    ]
    .map(|sql| {
        conn.query_row(sql, [], |row| row.get::<_, Option<String>>(0))
            .unwrap()
            .unwrap_or_default()
    })
    .to_vec()
}

fn held(conn: &Connection) -> Vec<(String, f64)> {
    let rows = repo::held(conn, &repo::Whose::of("xtb")).unwrap();
    let mut held: Vec<_> = rows.into_iter().map(|row| (row.isin, row.qty)).collect();
    held.sort_by(|a, b| a.0.cmp(&b.0));
    held
}

fn text(result: Result<impl std::fmt::Debug, AppError>) -> String {
    result.unwrap_err().to_string()
}

#[tokio::test]
async fn the_preview_tells_what_would_be_added_and_writes_nothing() {
    on_a_base(|conn| {
        let before = written(conn);
        let view = preview(conn, &sample("complet.xlsx")).unwrap();
        assert_eq!(written(conn), before);
        assert_eq!(
            (view.account.as_str(), view.account_kind),
            ("10000001", None)
        );
        assert_eq!(view.first_day.as_deref(), Some("2025-01-15"));
        assert_eq!(view.last_day, "2025-07-10");
        assert_eq!((view.new_count, view.known_count), (13, 0));
        let counts = Counts {
            buys: 3,
            sells: 2,
            dividends: 1,
            transfers: 4,
            others: 3,
        };
        assert_eq!(view.counts, counts);
        assert_eq!(view.new_lines.len(), LISTED);
        assert!(view.new_lines[0].ts >= view.new_lines[1].ts);
        assert_eq!((view.cfd_lines, view.titles.len()), (3, 3));
        assert!(view.gaps.is_empty());
    })
    .await;
}

#[tokio::test]
async fn the_import_writes_everything_and_the_same_file_adds_nothing() {
    on_a_base(|conn| {
        let bytes = sample("complet.xlsx");
        assert_eq!(
            commit(conn, &bytes, Some("CTO"), &choices(), NOW).unwrap(),
            13
        );
        let expected = [
            ("NL0000235190".to_owned(), 2.0),
            ("US5949181045".to_owned(), 6.0),
        ];
        assert_eq!(held(conn), expected);
        let row = connections::list(conn)
            .unwrap()
            .into_iter()
            .find(|row| row.id == "xtb")
            .unwrap();
        assert_eq!(row.last_sync_at, Some(NOW));
        assert_eq!(day(row.data_as_of.unwrap()), "2025-07-10");
        // Trade Republic has none of it.
        assert!(repo::movements(conn, &repo::Whose::of("tr"))
            .unwrap()
            .is_empty());

        let before = written(conn);
        let again = preview(conn, &bytes).unwrap();
        assert_eq!((again.new_count, again.known_count), (0, 13));
        assert_eq!(again.account_kind.as_deref(), Some("CTO"));
        assert!(again.gaps.is_empty());
        assert!(again
            .titles
            .iter()
            .all(|title| matches!(title.found, Match::Known { .. })));
        assert_eq!(commit(conn, &bytes, None, &[], NOW + 1).unwrap(), 0);
        let after = written(conn);
        assert_eq!(after[..6], before[..6]);
    })
    .await;
}

#[tokio::test]
async fn the_rest_is_added_to_what_an_earlier_file_gave_in_either_order() {
    on_a_base(|conn| {
        commit(conn, &sample("debut.xlsx"), Some("CTO"), &choices(), NOW).unwrap_err();
        let early = [choices()[0].clone(), choices()[2].clone()];
        assert_eq!(
            commit(conn, &sample("debut.xlsx"), Some("CTO"), &early, NOW).unwrap(),
            3
        );
        let view = preview(conn, &sample("complet.xlsx")).unwrap();
        assert_eq!((view.new_count, view.known_count), (10, 3));
        assert!(view.gaps.is_empty(), "{:?}", view.gaps);
        assert_eq!(
            commit(conn, &sample("complet.xlsx"), None, &choices(), NOW).unwrap(),
            10
        );
        let whole = (written(conn), held(conn));

        // The older file again: it brings back neither its positions nor its date.
        let old = preview(conn, &sample("debut.xlsx")).unwrap();
        assert!(old.new_count == 0 && old.gaps.is_empty(), "{:?}", old.gaps);
        commit(conn, &sample("debut.xlsx"), None, &[], NOW + 5).unwrap();
        assert_eq!((&written(conn)[..6], held(conn)), (&whole.0[..6], whole.1));
        let rows = connections::list(conn).unwrap();
        let row = rows.iter().find(|row| row.id == "xtb").unwrap();
        assert_eq!(day(row.data_as_of.unwrap()), "2025-07-10");
    })
    .await;
}

#[tokio::test]
async fn a_refusal_writes_nothing() {
    on_a_base(|conn| {
        let empty = written(conn);
        let whole = sample("complet.xlsx");
        assert!(text(commit(conn, &whole, None, &choices(), NOW)).contains("CTO ou un PEA"));
        assert!(text(commit(conn, &whole, Some("CTO"), &choices()[..2], NOW)).contains("EUNL.DE"));
        for name in [
            "ligne-illisible.xlsx",
            "colonne-absente.xlsx",
            "en-dollars.xlsx",
            "etranger.xlsx",
        ] {
            assert!(preview(conn, &sample(name)).is_err(), "{name}");
            assert!(
                commit(conn, &sample(name), Some("CTO"), &choices(), NOW).is_err(),
                "{name}"
            );
        }
        assert_eq!(written(conn), empty);

        commit(conn, &whole, Some("CTO"), &choices(), NOW).unwrap();
        let before = written(conn);
        let changed = sample("montant-change.xlsx");
        assert!(text(preview(conn, &changed)).contains("n'est plus la même"));
        assert!(commit(conn, &changed, None, &[], NOW).is_err());
        // Another ISIN for a symbol that already has operations would cut its history in two.
        let mut other = choices();
        other[1].isin = "FR0000120271".into();
        assert!(text(commit(conn, &whole, None, &other, NOW)).contains("déjà associé"));
        assert_eq!(written(conn), before);
    })
    .await;
}

#[tokio::test]
async fn a_gap_is_told_before_anything_is_added() {
    on_a_base(|conn| {
        let view = preview(conn, &sample("ecart-positions.xlsx")).unwrap();
        let gap = Gap {
            code: "AIR.FR".into(),
            name: "Airbus".into(),
            held: 0.0,
            computed: 2.0,
        };
        assert_eq!(view.gaps, [gap]);
    })
    .await;
}

#[tokio::test]
async fn the_deposits_of_a_pea_count_in_its_payments() {
    on_a_base(|conn| {
        let bytes = sample("complet.xlsx");
        commit(conn, &bytes, Some("PEA"), &choices(), NOW).unwrap();
        let flows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM transactions WHERE flow = 'PEA_DEPOSIT'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(flows, 2);
        assert_eq!(preview(conn, &bytes).unwrap().new_count, 0);
    })
    .await;
}

#[tokio::test]
async fn the_removal_takes_what_the_files_gave_and_nothing_else() {
    on_a_base(|conn| {
        conn.execute_batch(
            "INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
               VALUES('A', 'CTO', 'CTO', 'tr', 'A', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
               VALUES('A', 'US5949181045', 3, 1, 'tr');
             INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, isin, shares,
                                      amount, raw, connection_id)
               VALUES('t', 'A', 1, 'BUY', 'BUY', 'NONE', 'US5949181045', 3, 9, '{}', 'tr');",
        )
        .unwrap();
        let before = written(conn);
        commit(conn, &sample("complet.xlsx"), Some("CTO"), &choices(), NOW).unwrap();
        imports::remove(conn, "xtb").unwrap();
        let after = written(conn);
        assert_eq!(after[..4], before[..4]);
        assert_eq!(after[6], before[6]);
        // The ISINs confirmed stay: a new import brings everything back without asking.
        assert_eq!(
            commit(conn, &sample("complet.xlsx"), Some("CTO"), &[], NOW).unwrap(),
            13
        );
    })
    .await;
}

#[test]
fn a_period_that_stops_before_the_export_is_refused() {
    let mut statement = read(&sample("complet.xlsx")).unwrap();
    assert_eq!(end(&statement), statement.to);
    statement.to = statement.positions_at + 40 * 86_400;
    assert_eq!(end(&statement), statement.positions_at);
    assert!(text(read_current(&sample("periode-courte.xlsx"))).contains("jusqu'à aujourd'hui"));
}

/// On a real export, in a base in memory; prints counts only. The ISINs are invented.
#[tokio::test]
#[ignore = "needs a real export"]
async fn a_real_export_goes_through_the_import() {
    let bytes = std::fs::read(std::env::var("VIGIE_XTB_EXPORT").unwrap()).unwrap();
    on_a_base(move |conn| {
        let view = preview(conn, &bytes).unwrap();
        println!(
            "{:?}, {} titles, {} gaps",
            view.counts,
            view.titles.len(),
            view.gaps.len()
        );
        let isin = |index: usize| {
            (0..10)
                .map(|digit| format!("XX{index:09}{digit}"))
                .find(|isin| matching::is_isin(isin))
                .unwrap()
        };
        let choices: Vec<Choice> = view
            .titles
            .iter()
            .enumerate()
            .map(|(index, title)| Choice {
                code: title.code.clone(),
                isin: isin(index),
                name: None,
            })
            .collect();
        let added = commit(conn, &bytes, Some("CTO"), &choices, NOW).unwrap();
        assert_eq!(added, view.new_count);
        let again = preview(conn, &bytes).unwrap();
        assert!(again.new_count == 0 && again.gaps.is_empty() && view.gaps.is_empty());
        println!("{added} added, {} held", held(conn).len());
    })
    .await;
}

/// Times of an import of 5 000 operations: `node scripts/xtb-echantillons.mjs --gros <folder>`,
/// then `VIGIE_XTB_GROS=<folder>/gros.xlsx cargo test --release mesures_xtb -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "mesure : VIGIE_XTB_GROS=<fichier>"]
async fn mesures_xtb() {
    let path = std::env::var_os("VIGIE_XTB_GROS").expect("VIGIE_XTB_GROS");
    let bytes = std::fs::read(path).unwrap();
    let mut times: [Vec<f64>; 3] = Default::default();
    for _ in 0..20 {
        let bytes = bytes.clone();
        let db = Db::open_in_memory().unwrap();
        let taken = db
            .call(move |conn| {
                let clock = std::time::Instant::now();
                preview(conn, &bytes)?;
                let first = clock.elapsed();
                commit(conn, &bytes, Some("CTO"), &choices(), NOW)?;
                let second = clock.elapsed();
                commit(conn, &bytes, None, &[], NOW + 1)?;
                Ok([first, second - first, clock.elapsed() - second])
            })
            .await
            .unwrap();
        for (all, one) in times.iter_mut().zip(taken) {
            all.push(one.as_secs_f64() * 1000.0);
        }
    }
    println!("{} octets", bytes.len());
    for (name, mut all) in ["aperçu", "premier import", "même fichier"]
        .into_iter()
        .zip(times)
    {
        all.sort_by(f64::total_cmp);
        println!("{name} : médiane {:.1} ms, 95e {:.1} ms", all[10], all[18]);
    }
}
