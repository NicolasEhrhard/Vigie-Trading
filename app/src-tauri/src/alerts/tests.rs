use chrono::TimeZone;

use super::*;
use crate::broker::model::BrokerOperation;
use crate::db::repo::SourceRow;
use crate::domain::classify::Kind;
use crate::market::YAHOO;

const ISIN: &str = "US0000000001";

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

/// 15:30 in Paris, as the opening of New York.
fn at(day: NaiveDate) -> i64 {
    Paris
        .from_local_datetime(&day.and_hms_opt(15, 30, 0).unwrap())
        .unwrap()
        .timestamp()
}

/// A Thursday.
fn today() -> NaiveDate {
    date(12, 3)
}

fn live(price: f64, previous_close: f64, day: NaiveDate) -> LivePrice {
    LivePrice {
        price,
        previous_close,
        day: Some(day),
    }
}

async fn database() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.call(|conn| repo::instrument_seed(conn, ISIN, "Société fictive", "STOCK"))
        .await
        .unwrap();
    db
}

async fn add(db: &Db, isin: Option<&'static str>, kind: &'static str, params: Value, rearm: bool) {
    let rule = Rule::parse(kind, &params).unwrap();
    db.call(move |conn| {
        repo::alert_insert(
            conn,
            isin,
            rule.kind(),
            &rule.params().to_string(),
            rearm,
            1,
        )
    })
    .await
    .unwrap();
}

async fn rows(db: &Db) -> Vec<repo::AlertRow> {
    db.call(|conn| repo::alerts_all(conn)).await.unwrap()
}

/// The messages triggered by a price received on `day`, at that day's time.
async fn price(db: &Db, price: f64, previous: f64, day: NaiveDate) -> Vec<String> {
    let now = at(day) + 3600;
    // The clock of the test is the day of the price.
    check_price(db, ISIN, live(price, previous, day), now)
        .await
        .unwrap()
        .into_iter()
        .map(|alert| alert.message)
        .collect()
}

/// One candle a day ending the day before `end`, the last values given by `closes`.
fn candles(closes: &[f64], volumes: &[f64], end: NaiveDate) -> Vec<Candle> {
    closes
        .iter()
        .enumerate()
        .map(|(index, close)| {
            let back = Days::new((closes.len() - index) as u64);
            Candle {
                t: at(end.checked_sub_days(back).unwrap()),
                o: *close,
                h: close + 1.0,
                l: close - 1.0,
                c: *close,
                v: volumes.get(index).copied().unwrap_or(100.0),
            }
        })
        .collect()
}

async fn store(db: &Db, series: Vec<Candle>, currency: &'static str) {
    db.call(move |conn| {
        repo::sources_replace(
            conn,
            ISIN,
            &[SourceRow {
                source: YAHOO.into(),
                symbol: "FAUX".into(),
                exch_code: None,
                label: "Bourse fictive".into(),
                currency: Some(currency.into()),
                rank: 0,
            }],
        )?;
        repo::candles_store(conn, YAHOO, "FAUX", "1d", Some(0), &series, None, 1)
    })
    .await
    .unwrap();
}

async fn closes(db: &Db, day: NaiveDate) -> Vec<String> {
    check_closes(db, None, day, at(day))
        .await
        .unwrap()
        .into_iter()
        .map(|alert| alert.message)
        .collect()
}

fn next(day: NaiveDate) -> NaiveDate {
    day.succ_opt().unwrap()
}

#[test]
fn refuses_settings_that_make_no_sense() {
    for (kind, params) in [
        ("PRICE_ABOVE", json!({})),
        ("PRICE_BELOW", json!({ "price": 0 })),
        ("DAY_MOVE", json!({ "pct": -3 })),
        ("VS_PRU", json!({ "pct": 0 })),
        ("DRAWDOWN", json!({ "pct": 100 })),
        ("RSI", json!({})),
        ("RSI", json!({ "below": 130 })),
        ("MA_CROSS", json!({ "fast": 200, "slow": 50 })),
        ("VOLUME", json!({ "factor": 0 })),
        ("EARNINGS_SOON", json!({ "days": -1 })),
        ("UNKNOWN", json!({})),
    ] {
        assert_eq!(Rule::parse(kind, &params), None, "{kind} {params}");
    }
    assert_eq!(
        Rule::parse("VOLUME", &json!({})),
        Some(Rule::Volume { factor: 2.0 })
    );
    assert_eq!(
        Rule::parse("MA_CROSS", &json!({})),
        Some(Rule::MaCross {
            fast: 50,
            slow: 200
        })
    );
    assert_eq!(
        Rule::parse("EARNINGS_SOON", &json!({})),
        Some(Rule::EarningsSoon { days: 3 })
    );
}

#[test]
fn writes_figures_and_dates_in_french() {
    assert_eq!(euros(64.0), "64,00\u{a0}€");
    assert_eq!(euros(1234567.5), "1\u{202f}234\u{202f}567,50\u{a0}€");
    assert_eq!(short(20.0), "20");
    assert_eq!(short(5.34), "5,3");
    assert_eq!(short_date(date(10, 21)), "21 oct.");
}

#[tokio::test]
async fn a_price_alert_without_repeat_triggers_once() {
    let db = database().await;
    add(
        &db,
        Some(ISIN),
        "PRICE_ABOVE",
        json!({ "price": 64 }),
        false,
    )
    .await;
    add(
        &db,
        Some(ISIN),
        "PRICE_BELOW",
        json!({ "price": 52 }),
        false,
    )
    .await;
    let day = today();
    assert!(price(&db, 63.99, 60.0, day).await.is_empty());
    assert_eq!(
        price(&db, 64.0, 60.0, day).await,
        ["Le cours a dépassé 64,00\u{a0}€"]
    );
    assert!(price(&db, 60.0, 60.0, day).await.is_empty());
    assert!(price(&db, 70.0, 60.0, next(day)).await.is_empty());
    assert_eq!(
        price(&db, 50.0, 60.0, day).await,
        ["Le cours est passé sous 52,00\u{a0}€"]
    );
    let left = rows(&db).await;
    assert!(left
        .iter()
        .all(|row| !row.armed && row.last_triggered_at.is_some()));
    // Nothing left to follow.
    assert!(db
        .call(|conn| repo::alert_isins(conn))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn a_repeating_price_alert_waits_for_one_percent_on_the_other_side() {
    let db = database().await;
    add(
        &db,
        Some(ISIN),
        "PRICE_ABOVE",
        json!({ "price": 100 }),
        true,
    )
    .await;
    add(&db, Some(ISIN), "PRICE_BELOW", json!({ "price": 50 }), true).await;
    let day = today();
    assert_eq!(price(&db, 101.0, 99.0, day).await.len(), 1);
    // Not clearly back under.
    assert!(price(&db, 99.5, 99.0, day).await.is_empty());
    assert!(price(&db, 101.0, 99.0, day).await.is_empty());
    assert!(price(&db, 99.0, 99.0, day).await.is_empty());
    assert_eq!(price(&db, 100.0, 99.0, day).await.len(), 1);

    assert_eq!(price(&db, 50.0, 99.0, day).await.len(), 1);
    assert!(price(&db, 50.4, 99.0, day).await.is_empty());
    assert!(price(&db, 49.0, 99.0, day).await.is_empty());
    assert!(price(&db, 50.5, 99.0, day).await.is_empty());
    assert_eq!(price(&db, 49.0, 99.0, day).await.len(), 1);
    // The instrument stays followed while its alerts wait.
    assert_eq!(
        db.call(|conn| repo::alert_isins(conn)).await.unwrap(),
        [ISIN]
    );
}

#[tokio::test]
async fn a_move_of_the_day_triggers_once_a_day() {
    let db = database().await;
    add(&db, Some(ISIN), "DAY_MOVE", json!({ "pct": 5 }), true).await;
    let day = today();
    assert!(price(&db, 104.9, 100.0, day).await.is_empty());
    assert_eq!(
        price(&db, 105.3, 100.0, day).await,
        ["Hausse de 5,3 % aujourd'hui"]
    );
    assert!(price(&db, 108.0, 100.0, day).await.is_empty());
    // The next morning, before the opening, the price is still the one of the day before.
    let morning = at(next(day)) - 25_000;
    let stale = check_price(&db, ISIN, live(108.0, 100.0, day), morning)
        .await
        .unwrap();
    assert!(stale.is_empty());
    assert_eq!(
        price(&db, 94.0, 100.0, next(day)).await,
        ["Baisse de 6 % aujourd'hui"]
    );
}

/// A position of ten shares bought for 1 000 €.
async fn hold(db: &Db) {
    db.call(|conn| {
        repo::account_upsert(conn, "A", "CTO", "CTO")?;
        repo::transactions_upsert(
            conn,
            &[BrokerOperation {
                quantity: Some(10.0),
                price: Some(100.0),
                amount: 1000.0,
                ..BrokerOperation::sample("1", "A", 1, Kind::Buy, "BUY").on(Some(ISIN))
            }],
        )?;
        repo::positions_replace(conn, &["A".into()], &[("A".into(), ISIN.into(), 10.0)], 1)
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn the_gain_on_the_cost_price_triggers_and_comes_back_by_two_points() {
    let db = database().await;
    hold(&db).await;
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": 20 }), true).await;
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": -10 }), true).await;
    let day = today();
    assert!(price(&db, 119.0, 119.0, day).await.is_empty());
    assert_eq!(
        price(&db, 120.5, 119.0, day).await,
        ["Plus de 20 % au-dessus de ton prix de revient"]
    );
    assert!(price(&db, 119.0, 119.0, day).await.is_empty());
    assert!(price(&db, 121.0, 119.0, day).await.is_empty());
    assert!(price(&db, 118.0, 119.0, day).await.is_empty());
    assert_eq!(price(&db, 121.0, 119.0, day).await.len(), 1);

    assert!(price(&db, 91.0, 119.0, day).await.is_empty());
    assert_eq!(
        price(&db, 89.0, 119.0, day).await,
        ["Plus de 10 % sous ton prix de revient"]
    );
    assert!(price(&db, 91.0, 119.0, day).await.is_empty());
    assert!(price(&db, 89.0, 119.0, day).await.is_empty());
    assert!(price(&db, 92.5, 119.0, day).await.is_empty());
    assert_eq!(price(&db, 89.0, 119.0, day).await.len(), 1);
}

#[tokio::test]
async fn nothing_about_the_cost_price_of_what_is_not_held() {
    let db = database().await;
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": 20 }), true).await;
    assert!(price(&db, 500.0, 100.0, today()).await.is_empty());
}

#[tokio::test]
async fn the_drop_from_the_year_and_its_new_highs_and_lows() {
    let db = database().await;
    // A year between 79 and 121: highs are the closes plus one, lows minus one.
    store(
        &db,
        candles(&[80.0, 120.0, 100.0, 100.0], &[], today()),
        "EUR",
    )
    .await;
    add(&db, Some(ISIN), "DRAWDOWN", json!({ "pct": 15 }), true).await;
    add(&db, Some(ISIN), "HIGH_52W", json!({}), true).await;
    add(&db, Some(ISIN), "LOW_52W", json!({}), true).await;
    let day = today();
    // 14.9 % under 121, and neither a new high nor a new low.
    assert!(price(&db, 103.0, 100.0, day).await.is_empty());
    assert_eq!(
        price(&db, 102.5, 100.0, day).await,
        ["15,3 % sous son plus haut d'un an"]
    );
    // Back within 13 % of the high, then down again.
    assert!(price(&db, 104.0, 100.0, day).await.is_empty());
    assert!(price(&db, 102.0, 100.0, day).await.is_empty());
    assert!(price(&db, 106.0, 100.0, day).await.is_empty());
    assert_eq!(price(&db, 102.0, 100.0, day).await.len(), 1);

    assert!(price(&db, 121.0, 100.0, day).await.is_empty());
    assert_eq!(
        price(&db, 122.0, 100.0, day).await,
        ["Nouveau plus haut sur un an"]
    );
    // Once a day.
    assert!(price(&db, 125.0, 100.0, day).await.is_empty());
    assert_eq!(
        price(&db, 126.0, 100.0, next(day)).await,
        ["Nouveau plus haut sur un an"]
    );
    let low = price(&db, 78.0, 100.0, next(day)).await;
    assert!(low.contains(&"Nouveau plus bas sur un an".to_owned()));
}

#[tokio::test]
async fn a_price_in_euros_is_compared_with_candles_in_dollars_by_the_move_of_the_day() {
    let db = database().await;
    store(&db, candles(&[200.0, 200.0], &[], today()), "USD").await;
    add(&db, Some(ISIN), "HIGH_52W", json!({}), true).await;
    // 90 € against a close of 90 € the day before: still 200 $, under the high of 201 $.
    assert!(price(&db, 90.0, 90.0, today()).await.is_empty());
    // 1 % more is 202 $.
    assert_eq!(price(&db, 90.9, 90.0, today()).await.len(), 1);
}

#[tokio::test]
async fn old_candles_say_nothing_of_the_year() {
    let db = database().await;
    store(&db, candles(&[100.0, 100.0], &[], date(11, 10)), "EUR").await;
    add(&db, Some(ISIN), "HIGH_52W", json!({}), true).await;
    add(&db, Some(ISIN), "RSI", json!({ "above": 1 }), true).await;
    assert!(price(&db, 500.0, 100.0, today()).await.is_empty());
    assert!(closes(&db, today()).await.is_empty());
}

#[tokio::test]
async fn the_rsi_triggers_and_waits_to_be_between_40_and_60() {
    let db = database().await;
    add(
        &db,
        Some(ISIN),
        "RSI",
        json!({ "below": 30, "above": 70 }),
        true,
    )
    .await;
    let falling: Vec<f64> = (0..40).map(|index| 200.0 - f64::from(index)).collect();
    // As many rises as falls.
    let calm: Vec<f64> = (0..400).map(|index| 100.0 + f64::from(index % 2)).collect();
    let day = today();

    store(&db, candles(&calm, &[], day), "EUR").await;
    assert!(closes(&db, day).await.is_empty());
    store(&db, candles(&falling, &[], day), "EUR").await;
    assert_eq!(closes(&db, day).await, ["RSI à 0"]);
    assert!(closes(&db, day).await.is_empty());
    store(&db, candles(&calm, &[], day), "EUR").await;
    assert!(closes(&db, day).await.is_empty());
    assert!(rows(&db).await[0].armed);
    let rising: Vec<f64> = (0..400).map(|index| 100.0 + f64::from(index)).collect();
    store(&db, candles(&rising, &[], day), "EUR").await;
    assert_eq!(closes(&db, day).await, ["RSI à 100"]);
}

#[tokio::test]
async fn each_crossing_of_the_averages_is_told_once() {
    let db = database().await;
    add(
        &db,
        Some(ISIN),
        "MA_CROSS",
        json!({ "fast": 2, "slow": 4 }),
        true,
    )
    .await;
    let day = today();
    let up = [10.0, 9.0, 8.0, 7.0, 12.0];
    store(&db, candles(&up[..4], &[], day), "EUR").await;
    assert!(closes(&db, day).await.is_empty());
    // The same series one day later, with the close that crosses.
    let later = next(day);
    store(&db, candles(&up, &[], later), "EUR").await;
    assert_eq!(
        closes(&db, later).await,
        ["La moyenne 2 jours passe au-dessus de la 4 jours"]
    );
    assert!(closes(&db, later).await.is_empty());
    assert!(rows(&db).await[0].armed);
    let down = [10.0, 9.0, 8.0, 7.0, 12.0, 1.0];
    let last = next(later);
    store(&db, candles(&down, &[], last), "EUR").await;
    assert_eq!(
        closes(&db, last).await,
        ["La moyenne 2 jours passe sous la 4 jours"]
    );
}

#[tokio::test]
async fn an_unusual_volume_is_told_once_a_day_even_during_the_session() {
    let db = database().await;
    add(&db, Some(ISIN), "VOLUME", json!({ "factor": 3 }), true).await;
    let mut volumes = vec![100.0; 20];
    volumes.push(299.0);
    let closes_of = vec![10.0; 21];
    let day = today();
    // The last candle is the one of today.
    store(&db, candles(&closes_of, &volumes, next(day)), "EUR").await;
    assert!(closes(&db, day).await.is_empty());
    volumes[20] = 310.0;
    store(&db, candles(&closes_of, &volumes, next(day)), "EUR").await;
    assert_eq!(
        closes(&db, day).await,
        ["Volume 3,1 fois supérieur à la moyenne"]
    );
    volumes[20] = 500.0;
    store(&db, candles(&closes_of, &volumes, next(day)), "EUR").await;
    assert!(closes(&db, day).await.is_empty());
    assert!(closes(&db, next(day)).await.is_empty());
}

#[tokio::test]
async fn the_portfolio_triggers_once_a_day_and_says_nothing_in_discreet_mode() {
    let db = database().await;
    add(&db, None, "PORTFOLIO_DAY", json!({ "pct": 2 }), true).await;
    let day = today();
    assert!(check_portfolio(&db, -1.9, day, at(day))
        .await
        .unwrap()
        .is_empty());
    let told = check_portfolio(&db, -2.4, day, at(day)).await.unwrap();
    assert_eq!(told[0].name, "Vigie");
    assert_eq!(told[0].isin, None);
    assert_eq!(
        told[0].message,
        "Ton portefeuille fait \u{2212}2,4 % aujourd'hui"
    );
    assert!(check_portfolio(&db, -3.0, day, at(day))
        .await
        .unwrap()
        .is_empty());

    db.call(|conn| repo::setting_set(conn, DISCREET_KEY, "1"))
        .await
        .unwrap();
    let hidden = check_portfolio(&db, 2.0, next(day), at(next(day)))
        .await
        .unwrap();
    assert_eq!(hidden[0].message, HIDDEN);
    // The journal keeps the figure; the screen hides it.
    let journal = db
        .call(|conn| repo::alert_log_recent(conn, 50))
        .await
        .unwrap();
    assert_eq!(journal.len(), 2);
    assert_eq!(journal[0].message, "Ton portefeuille fait +2 % aujourd'hui");
}

#[tokio::test]
async fn discreet_mode_hides_the_gain_but_not_the_market() {
    let db = database().await;
    hold(&db).await;
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": 20 }), false).await;
    add(&db, Some(ISIN), "DAY_MOVE", json!({ "pct": 5 }), false).await;
    db.call(|conn| repo::setting_set(conn, DISCREET_KEY, "1"))
        .await
        .unwrap();
    assert_eq!(
        price(&db, 130.0, 100.0, today()).await,
        [HIDDEN, "Hausse de 30 % aujourd'hui"]
    );
}

#[tokio::test]
async fn the_results_are_announced_once_before_each_publication() {
    let db = database().await;
    let event = |day: NaiveDate| {
        format!(
            r#"{{"type":"EARNINGS_RELEASE","title":"Résultats","timestamp":{}}}"#,
            at(day) * 1000
        )
    };
    let details = format!(
        r#"{{"events":[{},{}]}}"#,
        event(date(12, 10)),
        event(date(12, 30))
    );
    db.call(move |conn| repo::document_save(conn, ISIN, STOCK_DETAILS, &details, 1))
        .await
        .unwrap();
    add(&db, Some(ISIN), "EARNINGS_SOON", json!({ "days": 3 }), true).await;
    assert_eq!(earnings_isins(&db).await.unwrap(), [ISIN]);
    let told = |day: NaiveDate| {
        let db = db.clone();
        async move {
            check_earnings(&db, ISIN, day, at(day))
                .await
                .unwrap()
                .into_iter()
                .map(|alert| alert.message)
                .collect::<Vec<_>>()
        }
    };
    assert!(told(date(12, 6)).await.is_empty());
    assert_eq!(
        told(date(12, 7)).await,
        ["Résultats dans 3 jours (le 10 déc.)"]
    );
    // Not again for the same publication, even on its day.
    assert!(told(date(12, 8)).await.is_empty());
    assert!(told(date(12, 10)).await.is_empty());
    assert!(told(date(12, 11)).await.is_empty());
    assert!(rows(&db).await[0].armed);
    assert_eq!(told(date(12, 29)).await, ["Résultats demain (le 30 déc.)"]);
}

#[test]
fn the_check_of_the_morning_is_made_once_from_eight() {
    let day = today();
    assert!(!morning_due(7, day, None));
    assert!(morning_due(8, day, None));
    assert!(morning_due(15, day, day.pred_opt()));
    assert!(!morning_due(15, day, Some(day)));
}

#[tokio::test]
async fn the_cost_price_of_each_broker_is_judged_alone() {
    let db = database().await;
    hold(&db).await;
    // Bought at 50 at another broker, at 100 at Trade Republic.
    db.call(|conn| {
        conn.execute_batch(&format!(
            "INSERT INTO connections(id, broker, label, environment) VALUES('xtb', 'XTB', 'XTB', 'LIVE');
             INSERT INTO accounts(id, kind, label, connection_id, external_id, family, currency)
               VALUES('xtb:1', 'CTO', 'CTO', 'xtb', '1', 'CASH', 'EUR');
             INSERT INTO broker_positions(account_id, isin, qty, synced_at, connection_id)
               VALUES('xtb:1', '{ISIN}', 10, 1, 'xtb');
             INSERT INTO transactions(id, account_id, ts, kind, broker_type, flow, isin, shares,
                                      amount, raw, connection_id)
               VALUES('xtb:1:a', 'xtb:1', 1, 'BUY', 'BUY', 'NONE', '{ISIN}', 10, 500, '{{}}', 'xtb');"
        ))?;
        Ok(())
    })
    .await
    .unwrap();
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": 60 }), true).await;
    add(&db, Some(ISIN), "VS_PRU", json!({ "pct": -5 }), true).await;
    // Together they would be at 75: 20 % above, and no loss.
    assert_eq!(
        price(&db, 90.0, 90.0, today()).await,
        [
            "Plus de 60 % au-dessus de ton prix de revient chez XTB",
            "Plus de 5 % sous ton prix de revient chez Trade Republic"
        ]
    );
}
