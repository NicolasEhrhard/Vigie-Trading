//! What is sent to Claude about an instrument and about the day (§ 7.8). Absent values are
//! left out. There is never a number of account, a name of person or an IBAN: the accounts
//! are only named `PEA`, `CTO` or `Crypto`.

use chrono::{Datelike, NaiveDate, Utc};
use serde_json::{json, Map, Value};

use crate::ai::analysis::Chart;
use crate::commands::read_entries;
use crate::db::quotes;
use crate::db::repo::{self, Whose};
use crate::db::Db;
use crate::domain::bilan::paris_day;
use crate::domain::perf::{self, Holding};
use crate::domain::technique;
use crate::error::AppError;
use crate::market::candles::{self, Candle};
use crate::market::Market;
use crate::sync::PriceBoard;
use crate::views::fiche::{self, SheetView};

const DAILY_CANDLES: usize = 260;
const WEEKLY_CANDLES: usize = 104;

/// Rounded to 2 decimals, like everything that is sent.
pub fn r2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Name of the type of an instrument, in the data of Claude.
pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "STOCK" => "Action",
        "ETF" => "ETF",
        "CRYPTO" => "Crypto",
        _ => "Autre",
    }
}

/// `PEA`, `CTO` or `Crypto`: never the number of the account.
pub fn account_name(kind: &str) -> &'static str {
    match kind {
        "PEA" => "PEA",
        "CTO" => "CTO",
        _ => "Crypto",
    }
}

fn put(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_owned(), value);
    }
}

fn number(value: Option<f64>) -> Option<Value> {
    value.map(|value| json!(r2(value)))
}

pub(crate) fn day_text(ts: i64) -> String {
    paris_day(ts).map(|day| day.to_string()).unwrap_or_default()
}

/// `[day, open, high, low, close]` of the last `count` candles.
pub(crate) fn rows(candles: &[Candle], count: usize) -> Vec<Value> {
    let from = candles.len().saturating_sub(count);
    candles[from..]
        .iter()
        .map(|candle| {
            json!([
                day_text(candle.t),
                r2(candle.o),
                r2(candle.h),
                r2(candle.l),
                r2(candle.c)
            ])
        })
        .collect()
}

fn figures(lines: &[fiche::Figure]) -> Value {
    Value::Object(
        lines
            .iter()
            .map(|line| (line.label.clone(), json!(line.value)))
            .collect(),
    )
}

/// The data of an instrument, and what is needed to check the analysis of it.
pub struct InstrumentContext {
    pub json: Value,
    /// The candles of the chart; absent when the instrument has none in the cache.
    pub chart: Option<Chart>,
    pub name: String,
}

impl InstrumentContext {
    /// The same data without the candles, for the tool `get_instrument` (§ 7.9).
    pub fn without_candles(mut self) -> Value {
        if let Value::Object(map) = &mut self.json {
            map.remove("bougiesJour");
            map.remove("bougiesSemaine");
        }
        self.json
    }
}

fn holding_position(sheet: &SheetView) -> Option<Value> {
    let position = sheet.position.as_ref()?;
    let mut map = Map::new();
    map.insert("compte".into(), json!(account_name(position.account)));
    map.insert("quantite".into(), json!(position.qty));
    map.insert("prixDeRevient".into(), json!(r2(position.pru)));
    map.insert("valeur".into(), json!(r2(position.value)));
    put(&mut map, "gainLatentPct", number(position.latent_pct));
    map.insert(
        "poidsDansLePortefeuillePct".into(),
        json!(r2(position.weight_pct)),
    );
    map.insert("dividendesRecus".into(), json!(r2(position.dividends)));
    put(
        &mut map,
        "premierAchat",
        position.first_buy.map(|day| json!(day.to_string())),
    );
    Some(Value::Object(map))
}

/// The values of each unit of time, as the table of the sheet reads them.
fn time_units(technical: &fiche::TechnicalData) -> Vec<Value> {
    let weekly = candles::weekly(&technical.daily);
    let four = technique::four_hours(&technical.hourly);
    let units: [(&str, &[Candle]); 4] = [
        ("Hebdo", &weekly),
        ("Jour", &technical.daily),
        ("4 heures", &four),
        ("1 heure", &technical.hourly),
    ];
    units
        .iter()
        .map(|(unit, candles)| {
            let values = technique::timeframe_values(candles);
            let reading = technique::timeframe(unit, candles);
            let mut map = Map::new();
            map.insert("unite".into(), json!(unit));
            put(&mut map, "mme20", number(values.ema20));
            put(&mut map, "mm50", number(values.sma50));
            put(&mut map, "mm200", number(values.sma200));
            put(&mut map, "cloture", number(values.close));
            put(&mut map, "macd", number(values.macd));
            put(&mut map, "signal", number(values.signal));
            put(&mut map, "histogramme", number(values.histogram));
            put(
                &mut map,
                "histogrammePrecedent",
                number(values.histogram_before),
            );
            put(&mut map, "rsi14", number(values.rsi));
            put(&mut map, "stochK", number(values.stoch_k));
            put(&mut map, "stochD", number(values.stoch_d));
            map.insert("lecture".into(), json!(reading.reading));
            Value::Object(map)
        })
        .collect()
}

/// `JJ/MM-JJ/MM` of the window of the seasonality.
fn season_window_text(today: NaiveDate) -> String {
    let ((start_month, start_day), (end_month, end_day)) = technique::season_window(today);
    format!("{start_day:02}/{start_month:02}-{end_day:02}/{end_month:02}")
}

/// The data of an instrument (§ 7.8): the sheet, the technical reading of the chart of the
/// displayed exchange, the news and the position. Reads the cache only.
pub async fn instrument_context(
    db: &Db,
    whose: &Whose,
    market: &Market,
    prices: &PriceBoard,
    isin: &str,
    today: NaiveDate,
) -> Result<InstrumentContext, AppError> {
    let (sheet, _, _) = fiche::build_sheet(db, whose, market, prices, isin).await?;
    let technical = fiche::technical_data(db, market, isin, today).await?;
    let news = fiche::news_items(db, isin).await?;
    let key = isin.to_owned();
    let connection = whose.connection().unwrap_or_default().to_owned();
    let (row, closes) = db
        .call(move |conn| {
            let closes = quotes::closes_for(conn, &connection, &key)?;
            Ok((repo::instrument_get(conn, &key)?, closes))
        })
        .await?;
    let name = row
        .as_ref()
        .map_or_else(|| isin.to_owned(), |row| row.name.clone());
    let kind = row.as_ref().map_or("OTHER", |row| row.kind.as_str());
    let tag = |wanted: &str| {
        sheet
            .tags
            .iter()
            .find(|tag| tag.kind == wanted)
            .map(|tag| json!(tag.name))
    };

    let mut title = Map::new();
    title.insert("nom".into(), json!(name));
    title.insert("isin".into(), json!(isin));
    title.insert("type".into(), json!(kind_label(kind)));
    if kind == "STOCK" {
        put(&mut title, "secteur", tag("sector"));
        put(&mut title, "pays", tag("country"));
    }
    put(
        &mut title,
        "eligiblePea",
        row.as_ref()
            .and_then(|row| row.pea_eligible)
            .map(Value::from),
    );
    put(
        &mut title,
        "bourse",
        technical.as_ref().map(|data| json!(data.series.label)),
    );

    // The price and the change of the day are those of Trade Republic.
    let live = prices.shown(whose.connection(), isin);
    let last_close = closes.values().next_back().copied();
    let change = live.and_then(|live| live.day_change_pct()).or_else(|| {
        let mut last_two = closes.values().rev();
        let (now, before) = (last_two.next()?, last_two.next()?);
        (*before > 0.0).then(|| (now / before - 1.0) * 100.0)
    });
    let mut price = Map::new();
    let current = live.map(|live| live.price).or(last_close).or_else(|| {
        technical
            .as_ref()
            .and_then(|data| data.daily.last().map(|c| c.c))
    });
    put(&mut price, "actuel", number(current));
    price.insert("devise".into(), json!("EUR"));
    put(&mut price, "variationJourPct", number(change));
    put(&mut price, "plusHaut52Semaines", number(sheet.high52));
    put(&mut price, "plusBas52Semaines", number(sheet.low52));
    put(
        &mut price,
        "mm200Pct",
        number(technical.as_ref().and_then(|data| data.view.mm200_pct)),
    );
    put(
        &mut price,
        "atr14",
        number(technical.as_ref().and_then(|data| data.view.atr)),
    );

    let mut map = Map::new();
    map.insert("titre".into(), Value::Object(title));
    map.insert("cours".into(), Value::Object(price));
    if let Some(data) = &technical {
        map.insert(
            "bougiesJour".into(),
            json!(rows(&data.daily, DAILY_CANDLES)),
        );
        map.insert(
            "bougiesSemaine".into(),
            json!(rows(&candles::weekly(&data.daily), WEEKLY_CANDLES)),
        );
        map.insert("unitesDeTemps".into(), json!(time_units(data)));
        let performances: Map<String, Value> = data
            .view
            .performances
            .iter()
            .filter_map(|card| Some((card.label.to_owned(), json!(r2(card.pct?)))))
            .collect();
        map.insert("performances".into(), Value::Object(performances));
        if let Some(season) = &data.view.season {
            map.insert(
                "saisonnalite".into(),
                json!({
                    "fenetre": season_window_text(today),
                    "moyennePct": r2(season.mean_pct),
                    "anneesEnHausse": format!("{} sur {}", season.up, season.total),
                    "creuxMoyenPct": r2(season.trough_pct),
                    "dixDernieresPct": r2(season.last10_pct),
                }),
            );
        }
    }
    let key_figures = match (&sheet.fund, kind) {
        (Some(fund), _) => fund.as_slice(),
        (None, "STOCK") => sheet.key_figures.as_slice(),
        _ => &[],
    };
    if !key_figures.is_empty() {
        map.insert("chiffresCles".into(), figures(key_figures));
    }
    if let Some(analysts) = &sheet.analysts {
        let mut opinions = Map::new();
        opinions.insert("achat".into(), json!(analysts.buy));
        opinions.insert("conserver".into(), json!(analysts.hold));
        opinions.insert("vente".into(), json!(analysts.sell));
        put(&mut opinions, "objectifMoyen", number(analysts.target_avg));
        put(&mut opinions, "objectifHaut", number(analysts.target_high));
        put(&mut opinions, "objectifBas", number(analysts.target_low));
        map.insert("analystes".into(), Value::Object(opinions));
    }
    if !sheet.events.is_empty() {
        map.insert(
            "agenda".into(),
            json!(sheet
                .events
                .iter()
                .map(|event| json!({ "date": event.day.to_string(), "evenement": event.label }))
                .collect::<Vec<_>>()),
        );
    }
    if !news.is_empty() {
        map.insert(
            "actualites".into(),
            json!(news
                .iter()
                .map(|item| {
                    let mut line = Map::new();
                    line.insert("date".into(), json!(day_text(item.ts)));
                    put(&mut line, "source", item.source.as_ref().map(|s| json!(s)));
                    line.insert("titre".into(), json!(item.title));
                    Value::Object(line)
                })
                .collect::<Vec<_>>()),
        );
    }
    put(&mut map, "position", holding_position(&sheet));

    let chart = technical.as_ref().and_then(|data| {
        Some(Chart {
            days: data
                .daily
                .iter()
                .filter_map(|candle| Some((paris_day(candle.t)?, candle.h, candle.l)))
                .collect(),
            atr: data.view.atr,
            last_close: data.daily.last()?.c,
        })
    });
    Ok(InstrumentContext {
        json: Value::Object(map),
        chart,
        name,
    })
}

/// The change of the day of the portfolio and of each position (§ 7.8).
pub async fn brief_context(
    db: &Db,
    whose: &Whose,
    prices: &PriceBoard,
    today: NaiveDate,
    now: i64,
) -> Result<Value, AppError> {
    let entries = db
        .call({
            let whose = whose.clone();
            move |conn| read_entries(conn, &whose)
        })
        .await?;
    let held: Vec<_> = entries.iter().filter(|entry| entry.qty > 0.0).collect();
    let total: f64 = held.iter().map(|entry| entry.value(prices)).sum();
    let holdings: Vec<Holding> = entries.iter().map(|entry| entry.holding.clone()).collect();
    let day = &perf::periods(&holdings, today, now, total)[0];
    let mut positions: Vec<(f64, Value)> = held
        .iter()
        .map(|entry| {
            let value = entry.value(prices);
            let holding = entry.holding.clone();
            let own = perf::periods(std::slice::from_ref(&holding), today, now, value);
            let own = &own[0];
            let change = prices
                .of(&entry.connection_id, &entry.isin)
                .and_then(|live| live.day_change_pct())
                .or(own.pct);
            let mut line = Map::new();
            line.insert("nom".into(), json!(entry.name));
            line.insert("isin".into(), json!(entry.isin));
            line.insert("compte".into(), json!(account_name(&entry.account_kind)));
            line.insert(
                "poidsPct".into(),
                json!(if total > 0.0 {
                    r2(value / total * 100.0)
                } else {
                    0.0
                }),
            );
            put(&mut line, "variationJourPct", number(change));
            line.insert("contributionJour".into(), json!(r2(own.gain)));
            (own.gain.abs(), Value::Object(line))
        })
        .collect();
    positions.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut portfolio = Map::new();
    portfolio.insert("valeur".into(), json!(r2(total)));
    portfolio.insert("gainJour".into(), json!(r2(day.gain)));
    put(&mut portfolio, "gainJourPct", number(day.pct));
    Ok(json!({
        "portefeuille": portfolio,
        "positions": positions.into_iter().map(|(_, line)| line).collect::<Vec<_>>(),
    }))
}

/// `JJ/MM/AAAA`, the date given to Claude with the data.
pub fn french_date(day: NaiveDate) -> String {
    format!("{:02}/{:02}/{}", day.day(), day.month(), day.year())
}

pub fn paris_today() -> NaiveDate {
    paris_day(Utc::now().timestamp()).unwrap_or_default()
}

/// The user message of an analysis or a brief.
pub fn user_message(request: &str, day: NaiveDate, data: &Value) -> String {
    format!(
        "{request} Date du jour : {}.\n\n<donnees>\n{data}\n</donnees>",
        french_date(day)
    )
}

#[cfg(test)]
pub(crate) mod test_data {
    //! A database with one held instrument and 400 days of candles, for the tests.

    use super::*;
    use crate::broker::model::BrokerOperation;
    use crate::domain::classify::Kind;
    use crate::error::ErrorLog;

    pub const SECRET_ACCOUNT: &str = "ACC-SECRET-4242424242";
    pub const ISIN: &str = "FR0000120271";

    pub fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    fn operation(kind: Kind, tr_type: &str, ts: i64, shares: f64, amount: f64) -> BrokerOperation {
        BrokerOperation {
            quantity: Some(shares),
            price: Some(100.0),
            amount,
            fee: 1.0,
            // The raw line would carry the number of the account.
            raw: format!("{{\"account\":\"{SECRET_ACCOUNT}\"}}"),
            ..BrokerOperation::sample(
                &format!("{tr_type}-{ts}"),
                SECRET_ACCOUNT,
                ts,
                kind,
                tr_type,
            )
            .on(Some(ISIN))
        }
    }

    /// A database with one held instrument and 400 days of candles.
    pub async fn database() -> (Db, Market, PriceBoard) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let db = Db::open_in_memory().unwrap();
        let errors = ErrorLog::new(db.clone(), || {});
        let market = Market::new(db.clone(), errors).unwrap();
        let first = day(2025, 10, 1);
        let candles: Vec<Candle> = (0..400)
            .map(|offset| {
                let date = first + chrono::Days::new(offset);
                let close = 50.0 + offset as f64 * 0.05;
                Candle {
                    t: chrono::TimeZone::from_utc_datetime(
                        &Utc,
                        &date.and_hms_opt(10, 0, 0).unwrap(),
                    )
                    .timestamp(),
                    o: close - 0.2,
                    h: close + 0.6,
                    l: close - 0.6,
                    c: close,
                    v: 10.0,
                }
            })
            .collect();
        db.call(move |conn| {
            repo::account_upsert(conn, SECRET_ACCOUNT, "PEA", "PEA")?;
            repo::instrument_save(
                conn,
                &repo::InstrumentRow {
                    isin: ISIN.to_owned(),
                    name: "TotalEnergies".to_owned(),
                    kind: "STOCK".to_owned(),
                    tr_exchange: None,
                    tr_symbol: None,
                    pea_eligible: Some(true),
                    updated_at: 5,
                },
            )?;
            repo::positions_replace(
                conn,
                &[SECRET_ACCOUNT.to_owned()],
                &[(SECRET_ACCOUNT.to_owned(), ISIN.to_owned(), 10.0)],
                1,
            )?;
            repo::transactions_upsert(
                conn,
                &[
                    operation(Kind::Buy, "BUY", 1_760_000_000, 10.0, 1001.0),
                    operation(Kind::Dividend, "DIVIDEND", 1_765_000_000, 0.0, 9.0),
                ],
            )?;
            repo::tags_replace(
                conn,
                ISIN,
                &[
                    ("sector".into(), "oil".into(), "Pétrole & Gaz".into()),
                    ("country".into(), "FR".into(), "France".into()),
                ],
            )?;
            repo::closes_upsert(
                conn,
                ISIN,
                &[
                    ("2026-11-26".to_owned(), 69.5),
                    ("2026-11-27".to_owned(), 70.0),
                ],
            )?;
            repo::sources_replace(
                conn,
                ISIN,
                &[repo::SourceRow {
                    source: "YAHOO".into(),
                    symbol: "TTE.PA".into(),
                    exch_code: None,
                    label: "Euronext Paris".into(),
                    currency: Some("EUR".into()),
                    rank: 0,
                }],
            )?;
            repo::candles_store(conn, "YAHOO", "TTE.PA", "1d", None, &candles, None, 1)
        })
        .await
        .unwrap();
        (db, market, PriceBoard::default())
    }
}

#[cfg(test)]
mod tests {
    use super::test_data::{database, day, ISIN, SECRET_ACCOUNT};
    use super::*;

    #[tokio::test]
    async fn the_data_of_an_instrument_have_no_number_of_account() {
        let (db, market, prices) = database().await;
        let context =
            instrument_context(&db, &Whose::Every, &market, &prices, ISIN, day(2026, 11, 3))
                .await
                .unwrap();
        let text = context.json.to_string();
        assert!(!text.contains(SECRET_ACCOUNT));
        assert!(!text.contains("ACC-"));
        let json = &context.json;
        assert_eq!(json["titre"]["nom"], "TotalEnergies");
        assert_eq!(json["titre"]["type"], "Action");
        assert_eq!(json["titre"]["secteur"], "Pétrole & Gaz");
        assert_eq!(json["titre"]["pays"], "France");
        assert_eq!(json["titre"]["eligiblePea"], true);
        assert_eq!(json["titre"]["bourse"], "Euronext Paris");
        assert_eq!(json["cours"]["actuel"], 70.0);
        assert_eq!(json["cours"]["devise"], "EUR");
        assert_eq!(json["position"]["compte"], "PEA");
        assert_eq!(json["position"]["quantite"], 10.0);
        assert_eq!(json["bougiesJour"].as_array().unwrap().len(), 260);
        assert_eq!(json["bougiesJour"][0].as_array().unwrap().len(), 5);
        assert_eq!(json["unitesDeTemps"].as_array().unwrap().len(), 4);
        assert_eq!(json["unitesDeTemps"][1]["unite"], "Jour");
        assert!(json["performances"]["1 mois"].is_number());
        assert!(context.chart.is_some());
        // Absent data are left out, not written as null.
        assert!(!text.contains("null"));
        let light = context.without_candles();
        assert!(light.get("bougiesJour").is_none() && light.get("bougiesSemaine").is_none());
    }

    #[tokio::test]
    async fn the_brief_has_the_day_of_each_position_without_account_number() {
        let (db, _, prices) = database().await;
        let brief = brief_context(
            &db,
            &Whose::Every,
            &prices,
            day(2026, 11, 30),
            1_796_000_000,
        )
        .await
        .unwrap();
        let text = brief.to_string();
        assert!(!text.contains(SECRET_ACCOUNT));
        assert_eq!(brief["positions"][0]["nom"], "TotalEnergies");
        assert_eq!(brief["positions"][0]["compte"], "PEA");
        assert!(brief["portefeuille"]["valeur"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn writes_the_message_of_the_user() {
        let message = user_message("Analyse ce titre.", day(2026, 11, 30), &json!({ "a": 1 }));
        assert_eq!(
            message,
            "Analyse ce titre. Date du jour : 30/11/2026.\n\n<donnees>\n{\"a\":1}\n</donnees>"
        );
        assert_eq!(season_window_text(day(2026, 12, 15)), "15/12-14/01");
        assert_eq!(r2(1.005), 1.0);
    }
}
