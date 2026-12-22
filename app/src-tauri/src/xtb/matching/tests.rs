use std::sync::Mutex;

use super::*;

const MSFT: &str = "US5949181045";
const AIR: &str = "NL0000235190";
const EUNL: &str = "IE00B4L5Y983";
const SEA: &str = "US81141R1005";

fn listing(exchange: &str, ticker: &str, name: &str) -> Listing {
    let json = serde_json::json!({ "ticker": ticker, "exchCode": exchange, "name": name });
    serde_json::from_value(json).unwrap()
}

fn listings_of(isin: &str) -> Vec<Listing> {
    match isin {
        MSFT => vec![
            listing("GY", "MSF", "MICROSOFT CORP"),
            listing("US", "MSFT", "MICROSOFT CORP"),
        ],
        AIR => vec![
            listing("GY", "AIR", "AIRBUS SE"),
            listing("FP", "AIR", "AIRBUS SE"),
        ],
        EUNL => vec![
            listing("GR", "EUNL", "ISHARES CORE MSCI WORLD"),
            listing("NA", "IWDA", "ISHARES CORE MSCI WORLD"),
        ],
        SEA => vec![listing("US", "SE", "SEA LTD-ADR")],
        _ => Vec::new(),
    }
}

#[derive(Default)]
struct Fake {
    answers: HashMap<&'static str, Vec<&'static str>>,
    offline: bool,
    unchecked: bool,
    searched: Mutex<Vec<String>>,
    asked: Mutex<Vec<String>>,
}

impl Sources for Fake {
    async fn search(&self, _code: &str, text: &str) -> Result<Vec<Candidate>, AppError> {
        self.searched.lock().unwrap().push(text.to_owned());
        if self.offline {
            return Err(AppError::NotConnected);
        }
        let found = self.answers.get(text).cloned().unwrap_or_default();
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn listings(&self, isins: &[String]) -> Result<Vec<Mapping>, AppError> {
        assert!(isins.len() <= BATCH_SIZE);
        self.asked.lock().unwrap().extend(isins.iter().cloned());
        if self.unchecked {
            return Err(AppError::NotConnected);
        }
        let mapping = |isin: &String| Mapping {
            data: listings_of(isin),
            warning: None,
            error: None,
        };
        Ok(isins.iter().map(mapping).collect())
    }
}

fn candidate(isin: &str) -> Candidate {
    Candidate {
        isin: isin.into(),
        name: format!("Nom de {isin}"),
    }
}

fn title(code: &str, name: &str) -> Title {
    Title {
        code: code.into(),
        name: name.into(),
        nature: Nature::Stock,
        held: false,
    }
}

fn export(name: &str) -> Statement {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/xtb-samples");
    super::super::read(&std::fs::read(folder.join(name)).unwrap()).unwrap()
}

fn choice(code: &str, isin: &str) -> Choice {
    Choice {
        code: code.into(),
        isin: isin.into(),
        name: None,
    }
}

#[test]
fn the_check_digit_of_an_isin_is_verified() {
    for isin in [MSFT, AIR, EUNL, SEA, "FR0000120271", "DE000A1EWWW0"] {
        assert!(is_isin(isin), "{isin}");
    }
    for wrong in [
        "US5949181046",
        "US5949181054",
        "NL000023519",
        "nl0000235190",
        "1L0000235190",
        "NL00002351é",
        "NL000023519A",
        "",
    ] {
        assert!(!is_isin(wrong), "{wrong}");
    }
    assert_eq!(typed_isin(" fr00 0012 0271 ").unwrap(), "FR0000120271");
    assert!(typed_isin("FR0000120272").is_err());
}

#[test]
fn the_symbol_and_the_exchange_must_both_agree() {
    let matches =
        |code: &str, isin: &str| matches!(judge(code, &listings_of(isin)), Verdict::Matches { .. });
    assert!(matches("MSFT.US", MSFT) && matches("AIR.FR", AIR));
    // A fund of Xetra is listed under « GR » alone.
    assert!(matches("EUNL.DE", EUNL));
    // The right symbol on another exchange, a suffix never seen, no suffix.
    assert!(!matches("MSFT.DE", MSFT) && !matches("MSFT.XX", MSFT) && !matches("MSFT", MSFT));
    let renamed = judge("SE1.US", &listings_of(SEA));
    let expected = Verdict::Differs {
        name: "SEA LTD-ADR".into(),
        symbols: vec!["SE".into()],
    };
    assert_eq!(renamed, expected);
    assert_eq!(judge("ZZZ.US", &[]), Verdict::Unknown);
    let share = [listing("US", "BRK/B", "BERKSHIRE")];
    assert!(matches!(judge("BRK.B.US", &share), Verdict::Matches { .. }));
}

#[test]
fn lists_each_title_once_the_held_ones_first() {
    let titles = titles(&export("complet.xlsx"));
    let seen: Vec<(&str, bool)> = titles.iter().map(|t| (t.code.as_str(), t.held)).collect();
    // Without the index of the CFD.
    assert_eq!(
        seen,
        [("AIR.FR", true), ("MSFT.US", true), ("EUNL.DE", false)]
    );
}

#[tokio::test]
async fn proposes_only_what_is_checked() {
    let db = Db::open_in_memory().unwrap();
    let sources = Fake {
        answers: HashMap::from([
            // The first answer is not the right one.
            ("AIR", vec!["US0378331005", AIR]),
            // Found by its name only.
            ("Microsoft", vec![MSFT]),
            // XTB renames the symbol: a suggestion, not a proposal.
            ("Sea", vec![SEA]),
            ("SE1", vec!["pas un isin"]),
            // The symbol without the digit XTB added.
            ("SE", vec![SEA]),
        ]),
        ..Default::default()
    };
    let titles = [
        title("AIR.FR", "Airbus"),
        title("MSFT.US", "Microsoft"),
        title("SE1.US", "Sea"),
        title("ZZZ.US", "Inconnu"),
    ];
    let matches = propose(&db, &sources, &titles).await.unwrap();
    assert!(!matches.partial);
    let proposed = |isin| Match::Proposed {
        candidate: candidate(isin),
    };
    let left = |isins: &[&str]| Match::ToChoose {
        candidates: isins.iter().map(|isin| candidate(isin)).collect(),
    };
    assert_eq!(
        matches.found,
        [proposed(AIR), proposed(MSFT), left(&[SEA]), left(&[])]
    );
    // What the symbol found is not searched by name, and no ISIN is asked twice.
    assert!(!sources
        .searched
        .lock()
        .unwrap()
        .contains(&"Airbus".to_owned()));
    let mut asked = sources.asked.lock().unwrap().clone();
    let count = asked.len();
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), count);
}

#[tokio::test]
async fn two_checked_candidates_are_left_to_the_user() {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| {
        for (isin, symbol) in [(MSFT, "ABC.DE"), (AIR, "ABC.DE")] {
            repo::instrument_seed(conn, isin, isin, "STOCK")?;
            let source = repo::SourceRow {
                source: "YAHOO".into(),
                symbol: symbol.into(),
                exch_code: Some("GY".into()),
                label: "Xetra".into(),
                currency: None,
                rank: 0,
            };
            repo::sources_replace(conn, isin, &[source])?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let matches = propose(&db, &Fake::default(), &[title("ABC.DE", "Abc")])
        .await
        .unwrap();
    assert!(matches!(&matches.found[0], Match::ToChoose { candidates } if candidates.len() == 2));
}

#[tokio::test]
async fn without_a_connection_what_vigie_knows_is_enough() {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| {
        repo::instrument_seed(conn, MSFT, "Microsoft Corp.", "STOCK")?;
        let source = repo::SourceRow {
            source: "YAHOO".into(),
            symbol: "MSFT".into(),
            exch_code: Some("US".into()),
            label: "Bourses américaines".into(),
            currency: None,
            rank: 0,
        };
        repo::sources_replace(conn, MSFT, &[source])?;
        associate(
            conn,
            &[title("EUNL.DE", "World")],
            &[choice("EUNL.DE", EUNL)],
        )
    })
    .await
    .unwrap();
    let sources = Fake {
        offline: true,
        ..Default::default()
    };
    let titles = [
        title("MSFT.US", "Microsoft"),
        title("EUNL.DE", "World"),
        title("AIR.FR", "Airbus"),
    ];
    let matches = propose(&db, &sources, &titles).await.unwrap();
    assert!(matches.partial);
    assert!(matches!(&matches.found[0], Match::Proposed { candidate } if candidate.isin == MSFT));
    assert!(matches!(&matches.found[1], Match::Known { candidate } if candidate.isin == EUNL));
    assert_eq!(
        matches.found[2],
        Match::ToChoose {
            candidates: Vec::new()
        }
    );
    assert!(sources.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn nothing_is_proposed_when_the_check_does_not_answer() {
    let db = Db::open_in_memory().unwrap();
    let sources = Fake {
        answers: HashMap::from([("AIR", vec![AIR])]),
        unchecked: true,
        ..Default::default()
    };
    let matches = propose(&db, &sources, &[title("AIR.FR", "Airbus")])
        .await
        .unwrap();
    assert!(matches.partial);
    assert_eq!(
        matches.found[0],
        Match::ToChoose {
            candidates: vec![candidate(AIR)]
        }
    );
    assert!(check(&sources, "AIR.FR", AIR).await.is_err());
}

#[tokio::test]
async fn checks_what_the_user_types() {
    let sources = Fake::default();
    let (isin, verdict) = check(&sources, "AIR.FR", "nl0000235190").await.unwrap();
    assert_eq!(isin, AIR);
    assert!(matches!(verdict, Verdict::Matches { .. }));
    assert!(check(&sources, "AIR.FR", "NL0000235191").await.is_err());
    // Not sent anywhere: the check digit was wrong.
    assert_eq!(sources.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_choices_give_their_isin_to_every_line() {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| {
        let mut statement = export("complet.xlsx");
        let titles = titles(&statement);
        // A sheet already there keeps its name.
        repo::instrument_seed(conn, AIR, "Airbus SE", "STOCK")?;
        associate(
            conn,
            &titles,
            &[choice("AIR.FR", AIR), choice("MSFT.US", MSFT)],
        )?;
        let missing = with_isins(conn, &mut statement).unwrap_err().to_string();
        assert!(
            missing.contains("EUNL.DE") && !missing.contains("AIR.FR"),
            "{missing}"
        );
        associate(conn, &titles, &[choice("EUNL.DE", EUNL)])?;
        with_isins(conn, &mut statement)?;
        let instruments = statement
            .operations
            .operations
            .iter()
            .filter_map(|o| o.instrument.as_ref());
        assert!(instruments.clone().count() > 5 && instruments.clone().all(|i| i.isin.is_some()));
        assert!(statement
            .positions
            .iter()
            .all(|p| p.instrument.isin.is_some()));
        let sheet = |isin| repo::instrument_get(conn, isin).unwrap().unwrap();
        assert_eq!(sheet(AIR).name, "Airbus SE");
        assert_eq!(
            (sheet(EUNL).name.as_str(), sheet(EUNL).kind.as_str()),
            ("Core MSCI World", "ETF")
        );
        // Neither a wrong ISIN nor a title of another file.
        assert!(associate(conn, &titles, &[choice("AIR.FR", "NL0000235191")]).is_err());
        assert!(associate(conn, &titles, &[choice("ZZZ.US", MSFT)]).is_err());
        // The symbols of XTB are its own.
        assert_eq!(
            repo::isin_by_alias(conn, catalogue::TRADE_REPUBLIC, "AIR.FR")?,
            None
        );
        Ok(())
    })
    .await
    .unwrap();
}

/// Asks OpenFIGI for public ISINs: `cargo test open_figi -- --ignored`.
#[tokio::test]
#[ignore = "asks the network"]
async fn open_figi_agrees_on_well_known_instruments() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = Db::open_in_memory().unwrap();
    let errors = crate::error::ErrorLog::new(db.clone(), || {});
    let market = crate::market::Market::new(db, errors).unwrap();
    let online = super::super::Online {
        channel: None,
        market: &market,
    };
    for (code, isin) in [("MSFT.US", MSFT), ("AIR.FR", AIR), ("EUNL.DE", EUNL)] {
        let (_, verdict) = check(&online, code, isin).await.unwrap();
        assert!(
            matches!(verdict, Verdict::Matches { .. }),
            "{code}: {verdict:?}"
        );
    }
    let (_, renamed) = check(&online, "SE1.US", SEA).await.unwrap();
    assert!(matches!(renamed, Verdict::Differs { .. }), "{renamed:?}");
}

/// Asks TradingView for public symbols: `cargo test trading_view -- --ignored`.
#[tokio::test]
#[ignore = "asks the network"]
async fn trading_view_finds_what_trade_republic_is_not_there_for() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = Db::open_in_memory().unwrap();
    let errors = crate::error::ErrorLog::new(db.clone(), || {});
    let market = crate::market::Market::new(db.clone(), errors).unwrap();
    let online = super::super::Online {
        channel: None,
        market: &market,
    };
    let titles = [
        title("RKLB.US", "Rocket Lab"),
        title("SE1.US", "Sea"),
        title("NCLR.UK", "Uranium and Nuclear Energy"),
        title("USAR.US", "USA Rare Earth"),
        title("AIR.FR", "Airbus"),
        title("EUNL.DE", "Core MSCI World"),
    ];
    let matches = propose(&db, &online, &titles).await.unwrap();
    for (title, found) in titles.iter().zip(&matches.found) {
        println!("{} {found:?}", title.code);
    }
    assert!(!matches.partial);
    // The search by ISIN gives a title found its first sheet.
    let hits = market.search_symbols(AIR).await.unwrap();
    let found = crate::market::tradingview::titles(hits);
    assert!(found.iter().any(|hit| hit.isin.as_deref() == Some(AIR)));
}

/// A command of Tauri needs a future that moves between threads: checked by the compiler.
#[allow(dead_code)]
fn the_search_can_run_in_a_command(db: &Db, online: super::super::Online<'_>, titles: &[Title]) {
    fn sendable<T: Send>(_: T) {}
    sendable(propose(db, &online, titles));
}
