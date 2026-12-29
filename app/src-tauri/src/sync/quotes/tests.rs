use super::*;
use crate::commands::{portfolio_summary_at, watchlist_items};
use crate::db::repo::{SourceRow, Whose};

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn noon(text: &str) -> i64 {
    day(text)
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp()
}

fn source(symbol: &str) -> SourceRow {
    SourceRow {
        source: YAHOO.into(),
        symbol: symbol.into(),
        exch_code: None,
        label: String::new(),
        currency: None,
        rank: 0,
    }
}

#[test]
fn the_american_exchange_of_the_broker_comes_first_then_the_places_in_euros() {
    let order = |code: &str, sources: &[&str]| -> Vec<(String, bool)> {
        let sources: Vec<SourceRow> = sources.iter().map(|symbol| source(symbol)).collect();
        places(&[code.to_owned()], &sources)
            .into_iter()
            .map(|place| (place.symbol, place.checked))
            .collect()
    };
    assert_eq!(
        order("MSFT.US", &["MSFT", "MSF.DE"]),
        [("MSFT".into(), true), ("MSF.DE".into(), true)]
    );
    // Bought in euros: the American exchange waits.
    assert_eq!(
        order("MSF.DE", &["MSFT", "MSF.DE"]),
        [("MSF.DE".into(), true), ("MSFT".into(), true)]
    );
    // A symbol the ISIN does not confirm gets no such place.
    assert_eq!(
        order("XYZ1.US", &["XYZ", "ABC.DE"]),
        [
            ("ABC.DE".into(), true),
            ("XYZ1".into(), false),
            ("XYZ".into(), true)
        ]
    );
    // The exchange of the broker, not known by the ISIN: tried first, but to be verified.
    assert_eq!(
        order("EUNL.DE", &["IWDA.L", "IWDA.AS"]),
        [
            ("EUNL.DE".into(), false),
            ("IWDA.AS".into(), true),
            ("IWDA.L".into(), true)
        ]
    );
    assert_eq!(order("BRK.B.US", &[]), [("BRK-B".into(), false)]);
    assert!(order("GOLD", &[]).is_empty());
}

#[test]
fn a_close_is_brought_to_euros_at_the_rate_of_its_day() {
    let rates = BTreeMap::from([(day("2026-12-17"), 1.25), (day("2026-12-18"), 0.8)]);
    let closes = vec![
        (day("2026-12-01"), 100.0),
        (day("2026-12-17"), 100.0),
        // A Saturday: the rate of the Friday.
        (day("2026-12-19"), 100.0),
    ];
    // Before any rate, no amount is made up.
    assert_eq!(
        in_euros(closes.clone(), 1.0, &rates),
        [(day("2026-12-17"), 80.0), (day("2026-12-19"), 125.0)]
    );
    let (currency, worth) = unit("GBp");
    assert_eq!(currency, "GBP");
    assert!((in_euros(closes, worth, &rates)[0].1 - 0.8).abs() < 1e-9);
}

#[test]
fn a_place_that_quotes_something_else_is_refused() {
    let closes = [(day("2026-03-02"), 100.0), (day("2026-03-03"), 102.0)];
    let near = [(noon("2026-03-02"), 98.0), (noon("2026-03-03"), 105.0)];
    assert_eq!(agrees(&near, &closes), Some(true));
    let far = [(noon("2026-03-02"), 9.8), (noon("2026-03-03"), 10.5)];
    assert_eq!(agrees(&far, &closes), Some(false));
    assert_eq!(agrees(&[(noon("2026-04-02"), 98.0)], &closes), None);
}

#[test]
fn the_price_starts_from_the_close_before_it() {
    let closes = BTreeMap::from([(day("2026-12-18"), 10.0), (day("2026-12-21"), 11.0)]);
    let live = latest(&closes).unwrap();
    assert_eq!((live.price, live.previous_close), (11.0, 10.0));
    assert_eq!(live.day, Some(day("2026-12-21")));
    assert_eq!(latest(&BTreeMap::new()), None);
}

/// A base where Trade Republic and another broker hold the same instrument; the other also holds
/// `LOST`, that nobody quotes, and sold `GONE`, that nobody quotes any more.
async fn base() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| {
        conn.execute_batch(&format!(
            "INSERT INTO connections(id, broker, label, environment) VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency) VALUES
               ('A', 'CTO', 'CTO', 'tr', 'A', 'CASH', 'EUR'),
               ('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id) VALUES
               ('A', 'BOTH', 2, 1, 'tr'), ('xtb:1', 'BOTH', 3, 1, 'xtb'), ('xtb:1', 'LOST', 4, 1, 'xtb');
             INSERT INTO tr_daily_close(isin, day, close) VALUES('BOTH', '2026-12-18', 50);
             INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, isin, shares,
                                      amount, raw, connection_id) VALUES
               ('1', 'xtb:1', {bought}, 'BUY', 'BUY', 'NONE', 'BOTH', 3, 120, '{{}}', 'xtb'),
               ('2', 'xtb:1', {bought}, 'BUY', 'BUY', 'NONE', 'LOST', 4, 40, '{{}}', 'xtb'),
               ('3', 'xtb:1', {bought}, 'BUY', 'BUY', 'NONE', 'GONE', 1, 100, '{{}}', 'xtb'),
               ('4', 'xtb:1', {sold}, 'SELL', 'SELL', 'NONE', 'GONE', 1, 110, '{{}}', 'xtb');",
            bought = noon("2026-06-01"),
            sold = noon("2026-12-16"),
        ))?;
        let closes = [(day("2026-12-18"), 48.0), (day("2026-12-21"), 49.0)];
        quotes::save(conn, "BOTH", "BOTH.PA|EUR", &closes)
    })
    .await
    .unwrap();
    db
}

#[tokio::test]
async fn trade_republic_is_not_asked_the_closes_of_another_broker() {
    let held = |connection: Option<&'static str>| async move {
        base()
            .await
            .call(move |conn| crate::db::repo::isins_held_since(conn, connection, 0))
            .await
            .unwrap()
    };
    assert_eq!(held(Some("tr")).await, ["BOTH"]);
    assert_eq!(held(None).await, ["BOTH", "GONE", "LOST"]);
}

async fn summary(db: &Db, connection: &str, prices: &PriceBoard) -> serde_json::Value {
    let now = noon("2026-12-22");
    let whose = Whose::of(connection);
    let view = portfolio_summary_at(db, &whose, prices, "ALL", day("2026-12-22"), now).await;
    serde_json::to_value(view.unwrap()).unwrap()
}

#[tokio::test]
async fn each_broker_is_valued_with_its_own_prices() {
    let db = base().await;
    let prices = PriceBoard::default();
    let live = |price| LivePrice {
        price,
        previous_close: 49.0,
        day: Some(day("2026-12-22")),
    };
    // Without any price now: the closes of each. What has no price counts at what was paid.
    assert_eq!(summary(&db, "tr", &prices).await["total"], 100.0);
    let other = summary(&db, "xtb", &prices).await;
    assert_eq!(
        (&other["total"], &other["unpriced"]),
        (&187.0.into(), &1.into())
    );
    let lost = &other["positions"][1];
    assert_eq!(
        (&lost["isin"], &lost["unpriced"]),
        (&"LOST".into(), &true.into())
    );
    assert!(lost.get("gainPct").is_none());
    assert_eq!(other["today"]["gain"], 0.0);

    // The price of one never enters the figures of the other.
    prices.update("BOTH", live(60.0));
    assert_eq!(summary(&db, "xtb", &prices).await["total"], 187.0);
    assert!(prices.update_market("BOTH", live(51.0)));
    assert!(!prices.update_market("BOTH", live(51.0)));
    assert_eq!(summary(&db, "tr", &prices).await["total"], 120.0);
    let other = summary(&db, "xtb", &prices).await;
    assert_eq!(
        (&other["total"], &other["today"]["gain"]),
        (&193.0.into(), &6.0.into())
    );
    let list = watchlist_items(&db, &Whose::of("xtb"), &prices, crate::commands::today())
        .await
        .unwrap();
    let list = serde_json::to_value(list).unwrap();
    assert_eq!(list[0]["price"], 51.0);

    // An alert belongs to no broker: the price in real time first.
    assert_eq!(prices.any("BOTH").map(|live| live.price), Some(60.0));
    // The session of Trade Republic ends: only its prices leave.
    prices.clear();
    assert_eq!(prices.any("BOTH").map(|live| live.price), Some(51.0));
    assert_eq!(summary(&db, "tr", &prices).await["total"], 100.0);
    assert_eq!(summary(&db, "xtb", &prices).await["total"], 193.0);
}

#[tokio::test]
async fn what_nobody_quotes_any_more_does_not_invent_a_gain_when_it_is_sold() {
    let db = base().await;
    let view = summary(&db, "xtb", &PriceBoard::default()).await;
    // Sold 110, bought 100 in June: the month saw no more than the 10 € of difference, and the
    // three shares of BOTH did not move since they are known (147 € now, 120 € paid).
    let month = view["periods"].as_array().unwrap();
    let month = month
        .iter()
        .find(|period| period["label"] == "Ce mois-ci")
        .unwrap();
    assert_eq!(month["gain"], 37.0);
}

#[tokio::test]
async fn what_is_wanted_is_that_of_the_brokers_without_prices() {
    let db = base().await;
    let list = db.call(|conn| quotes::wanted(conn)).await.unwrap();
    let names: Vec<(&str, bool)> = list.iter().map(|l| (l.isin.as_str(), l.followed)).collect();
    assert_eq!(names, [("BOTH", true), ("LOST", true), ("GONE", false)]);
    assert_eq!(list[0].trades, [(noon("2026-06-01"), 40.0)]);
    // Another place takes the whole room: two never mix.
    db.call(|conn| quotes::save(conn, "BOTH", "BOTH.DE|EUR", &[(day("2026-12-21"), 49.5)]))
        .await
        .unwrap();
    let kept = db
        .call(|conn| quotes::kept(conn, "BOTH"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (kept.place.as_str(), kept.first),
        ("BOTH.DE|EUR", day("2026-12-21"))
    );

    db.call(|conn| {
        conn.execute_batch("DELETE FROM transactions; DELETE FROM broker_positions WHERE connection_id = 'xtb'; DELETE FROM accounts WHERE id = 'xtb:1';")?;
        assert!(quotes::wanted(conn)?.is_empty());
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn without_yahoo_the_closes_kept_stay_and_the_search_is_not_put_off() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = base().await;
    let errors = ErrorLog::new(db.clone(), || {});
    let quotes = Quotes {
        market: Arc::new(Market::unreachable(db.clone(), errors.clone())),
        db: db.clone(),
        errors,
        prices: PriceBoard::default(),
        emit: crate::sync::silent(),
        wake: Arc::default(),
    };
    // A price read before the breakdown is no longer one of now.
    let old = LivePrice {
        price: 90.0,
        previous_close: 0.0,
        day: None,
    };
    quotes.prices.update_market("BOTH", old);
    let line = Wanted {
        isin: "BOTH".into(),
        held: true,
        followed: true,
        trades: vec![(noon("2020-06-01"), 40.0)],
        codes: vec!["BOTH.FR".into()],
        insured: None,
    };
    let mut tried = HashMap::new();
    assert!(!quotes.follow(&line, 1, &mut tried).await.unwrap());
    assert!(tried.is_empty());
    assert_eq!(quotes.prices.of("xtb", "BOTH"), None);
    assert_eq!(summary(&db, "xtb", &quotes.prices).await["total"], 187.0);
}

/// Public instruments, invented trades: euros, dollars, pence, and a split.
#[tokio::test]
#[ignore = "asks Yahoo and the European Central Bank"]
async fn the_real_services_price_every_kind_of_place() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = Db::open_in_memory().unwrap();
    let errors = ErrorLog::new(db.clone(), || {});
    let quotes = Quotes {
        market: Arc::new(Market::new(db.clone(), errors.clone()).unwrap()),
        db: db.clone(),
        errors,
        prices: PriceBoard::default(),
        emit: crate::sync::silent(),
        wake: Arc::default(),
    };
    let lines = [
        // About what they were quoted, in euros, those days.
        ("FR0000120073", "AI.FR", noon("2024-03-01"), 187.0),
        ("US5949181045", "MSFT.US", noon("2024-03-01"), 383.0),
        ("GB00BH4HKS39", "VOD.UK", noon("2024-03-01"), 0.81),
        ("US67066G1040", "NVDA.US", noon("2024-03-01"), 760.0),
    ];
    for (isin, code, ts, paid) in lines {
        let line = Wanted {
            isin: isin.into(),
            held: true,
            followed: true,
            trades: vec![(ts, paid)],
            codes: vec![code.into()],
            insured: None,
        };
        let mut tried = HashMap::new();
        quotes
            .follow(&line, Utc::now().timestamp(), &mut tried)
            .await
            .unwrap();
        let live = quotes.prices.of("xtb", isin);
        let closes = db
            .call(move |conn| quotes::closes(conn, isin))
            .await
            .unwrap();
        println!(
            "{code}: {live:?}, {} closes, {:?}",
            closes.len(),
            closes.get(&day("2024-03-01"))
        );
        assert!(live.is_some(), "{code}");
        assert!(closes.len() > 600, "{code}");
    }
    let series = day_series(&db, &quotes.market, "US5949181045")
        .await
        .unwrap();
    println!("{} points of the day", series.len());
}

/// An American share kept until now at a place in euros, with the prices paid at the broker.
#[tokio::test]
#[ignore = "asks OpenFIGI, Yahoo and the European Central Bank"]
async fn the_real_services_bring_an_american_share_back_to_its_exchange() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = Db::open_in_memory().unwrap();
    let errors = ErrorLog::new(db.clone(), || {});
    let quotes = Quotes {
        market: Arc::new(Market::new(db.clone(), errors.clone()).unwrap()),
        db: db.clone(),
        errors,
        prices: PriceBoard::default(),
        emit: crate::sync::silent(),
        wake: Arc::default(),
    };
    let isin = "US5949181045";
    let today = crate::commands::today();
    db.call(move |conn| {
        crate::db::repo::instrument_seed(conn, isin, "Microsoft", "STOCK")?;
        let closes = [(day("2024-02-26"), 380.0), (today, 400.0)];
        quotes::save(conn, isin, "1MSFT.MI|EUR", &closes)
    })
    .await
    .unwrap();
    quotes.market.resolve(&[isin.into()]).await.unwrap();
    let line = Wanted {
        isin: isin.into(),
        held: true,
        followed: true,
        trades: vec![(noon("2024-03-01"), 383.0)],
        codes: vec!["MSFT.US".into()],
        insured: None,
    };
    let now = Utc::now().timestamp();
    quotes
        .follow(&line, now, &mut HashMap::new())
        .await
        .unwrap();
    let kept = quotes.kept(isin).await.unwrap().unwrap();
    assert_eq!(kept.place, "MSFT|USD");
}

#[test]
fn a_move_of_an_earlier_day_says_its_day() {
    let board = PriceBoard::default();
    let yesterday = LivePrice {
        price: 0.62,
        previous_close: 0.73,
        day: Some(day("2026-12-21")),
    };
    board.update_market("T1", yesterday);
    let past = |connection, today| board.past_session(Some(connection), "T1", day(today));
    assert_eq!(past("xtb", "2026-12-22"), Some(day("2026-12-21")));
    assert_eq!(past("xtb", "2026-12-21"), None);
    // Trade Republic has its own prices: this one of the market is not its.
    assert_eq!(past("tr", "2026-12-22"), None);
    board.update("T1", yesterday);
    assert_eq!(past("tr", "2026-12-22"), Some(day("2026-12-21")));
    assert_eq!(past("tr", "2026-12-21"), None);
}

/// Two statements of a contract that hold `isin`, and only the last one another fund.
fn insure(conn: &rusqlite::Connection, isin: &str, on: &str, price: f64) -> Result<(), AppError> {
    use crate::db::insurance::{contract_save, statement_save, Statement};
    use crate::domain::insurance::{Kind, Line, Units};
    conn.execute(
        "INSERT INTO connections(id, broker, label, environment)
         VALUES('linxea', 'LINXEA', 'Linxea', 'LIVE')",
        [],
    )?;
    let line = |isin: &str, on: &str| Line {
        name: isin.into(),
        isin: Some(isin.into()),
        kind: Kind::Fund,
        units: Some(Units {
            count: 10.0,
            price,
            day: day(on),
        }),
        amount: 10.0 * price,
        cost: Some(price),
    };
    let contract = contract_save(conn, "linxea", "10000002", "Contrat inventé")?;
    let first = Statement {
        day: day("2026-09-18"),
        lines: vec![line(isin, "2026-09-18"), line("SOLD", "2026-09-18")],
    };
    let last = Statement {
        day: day(on),
        lines: vec![line(isin, on)],
    };
    statement_save(conn, contract, &first, 1)?;
    statement_save(conn, contract, &last, 1)
}

#[tokio::test]
async fn a_contract_alone_brings_what_it_holds_and_nothing_else() {
    let db = Db::open_in_memory().unwrap();
    let list = db
        .call(|conn| {
            // An alert of Trade Republic does not start to follow the market because of it.
            conn.execute_batch(
                "INSERT INTO local_watchlist(connection_id, isin, position) VALUES('xtb', 'SEEN', 1);",
            )?;
            insure(conn, "FUND", "2026-12-18", 20.0)?;
            quotes::wanted(conn)
        })
        .await
        .unwrap();
    let names: Vec<&str> = list.iter().map(|line| line.isin.as_str()).collect();
    assert_eq!(names, ["FUND"]);
    let insured = list[0].insured.unwrap();
    assert_eq!(insured.units.day, day("2026-12-18"));
    assert_eq!(insured.since, day("2025-09-18"));
}

#[tokio::test]
async fn a_fund_another_broker_holds_keeps_the_place_of_that_broker() {
    let db = base().await;
    let (before, after) = db
        .call(|conn| {
            let before = quotes::wanted(conn)?;
            insure(conn, "BOTH", "2026-12-18", 48.0)?;
            Ok((before, quotes::wanted(conn)?))
        })
        .await
        .unwrap();
    assert_eq!(before, after);
}

#[tokio::test]
async fn without_yahoo_a_contract_keeps_the_value_of_its_statement() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| insure(conn, "FUND", "2026-12-18", 20.0))
        .await
        .unwrap();
    let errors = ErrorLog::new(db.clone(), || {});
    let quotes = Quotes {
        market: Arc::new(Market::unreachable(db.clone(), errors.clone())),
        db: db.clone(),
        errors,
        prices: PriceBoard::default(),
        emit: crate::sync::silent(),
        wake: Arc::default(),
    };
    let mut tried = HashMap::new();
    quotes.turn(&mut tried).await.unwrap();
    // Asked again at the next turn.
    assert!(tried.is_empty());
    let view = db
        .call(|conn| crate::views::insurance::insurance_of(conn, "linxea"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.value, 200.0);
}

/// A public fund with the price it had one day, then with a price that is not its own.
#[tokio::test]
#[ignore = "asks OpenFIGI, Yahoo and the European Central Bank"]
async fn the_real_services_price_a_contract() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    for (price, expected) in [(110.0, true), (11.0, false)] {
        let db = Db::open_in_memory().unwrap();
        // The price of the statement is that of Yahoo, when it should agree.
        db.call(move |conn| {
            crate::db::repo::instrument_seed(conn, "IE00B4L5Y983", "iShares MSCI World", "ETF")?;
            insure(conn, "IE00B4L5Y983", "2026-12-17", price)
        })
        .await
        .unwrap();
        let errors = ErrorLog::new(db.clone(), || {});
        let quotes = Quotes {
            market: Arc::new(Market::new(db.clone(), errors.clone()).unwrap()),
            db: db.clone(),
            errors,
            prices: PriceBoard::default(),
            emit: crate::sync::silent(),
            wake: Arc::default(),
        };
        if expected {
            // What it was worth that day.
            let read = quotes.read("EUNL.DE", day("2026-12-10")).await.unwrap();
            let close = read
                .closes
                .iter()
                .find(|(on, _)| *on == day("2026-12-17"))
                .unwrap()
                .1;
            db.call(move |conn| {
                conn.execute(
                    "UPDATE ins_lines SET price = ?1, amount = 10 * ?1 WHERE price_day = '2026-12-17'",
                    [close],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        }
        quotes.turn(&mut HashMap::new()).await.unwrap();
        let view = db
            .call(|conn| crate::views::insurance::insurance_of(conn, "linxea"))
            .await
            .unwrap()
            .unwrap();
        let support = &view.contracts[0].supports[0];
        println!(
            "from_market {}, {} points, {:?}",
            support.from_market,
            support.history.len(),
            support.price_day
        );
        assert_eq!(support.from_market, expected);
    }
    let db = Db::open_in_memory().unwrap();
    let market = Market::new(db.clone(), ErrorLog::new(db, || {})).unwrap();
    println!("{:?}", market.yahoo_symbols("IE00B4L5Y983").await);
}

/// A real statement, from the file to the prices, in memory only. Says nothing of what it holds
/// but counts and whether the figures agree.
#[tokio::test]
#[ignore = "needs a statement (VIGIE_LINXEA_REEL), and asks the real services"]
async fn a_real_statement_is_added_and_priced() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let bytes = std::fs::read(std::env::var("VIGIE_LINXEA_REEL").unwrap()).unwrap();
    let db = Db::open_in_memory().unwrap();
    let today = crate::commands::today();
    let total = db
        .call(move |conn| {
            use crate::linxea::import;
            let found = import::preview(conn, &bytes, today)?;
            import::commit(conn, &bytes, 1, today)?;
            import::commit(conn, &bytes, 2, today)?;
            Ok(found.total)
        })
        .await
        .unwrap();
    let errors = ErrorLog::new(db.clone(), || {});
    let quotes = Quotes {
        market: Arc::new(Market::new(db.clone(), errors.clone()).unwrap()),
        db: db.clone(),
        errors,
        prices: PriceBoard::default(),
        emit: crate::sync::silent(),
        wake: Arc::default(),
    };
    quotes.turn(&mut HashMap::new()).await.unwrap();
    let view = db
        .call(|conn| crate::views::insurance::insurance_of(conn, "linxea"))
        .await
        .unwrap()
        .unwrap();
    assert!((view.value / total - 1.0).abs() < 0.2);
    for contract in &view.contracts {
        for support in &contract.supports {
            println!(
                "{}: priced by the market {}, {} points",
                support.kind,
                support.from_market,
                support.history.len()
            );
        }
        let account = contract.account.as_ref().unwrap();
        println!(
            "paid {:.2}, value {:.2}, gain {:.2}, {} points from {} to {}",
            account.paid,
            contract.value,
            account.gain.amount,
            account.value.len(),
            account.value.first().unwrap().day,
            account.value.last().unwrap().day
        );
        let jump = account
            .value
            .iter()
            .zip(&account.payments)
            .map(|(value, paid)| (value.value / paid.value - 1.0).abs())
            .fold(0.0, f64::max);
        println!(
            "largest distance between value and payments: {:.1} %",
            jump * 100.0
        );
        let last = account.value.last().unwrap().value;
        println!("curve ends {:.2} from the value", last - contract.value);
    }
}
