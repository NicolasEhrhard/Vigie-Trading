use super::*;
use crate::market::tradingview::parse;

const SEA: &str = "US81141R1005";
const AIR: &str = "NL0000235190";
const AAR: &str = "US0003611052";

/// The shape of an answer of TradingView, cut down to what is read.
fn hits() -> Vec<Hit> {
    let body = format!(
        r#"{{"symbols_remaining":0,"symbols":[
        {{"symbol":"AIR","description":"AAR Corp.","type":"stock","source_id":"NYSE","country":"US","isin":"{AAR}"}},
        {{"symbol":"AIR","description":"Airbus SE","type":"stock","source_id":"EURONEXT","country":"FR","isin":"{AIR}"}},
        {{"symbol":"AIR","description":"Airbus again","type":"dr","source_id":"BMV","country":"MX","isin":"{AIR}"}},
        {{"symbol":"AIR1!","description":"A future","type":"futures","source_id":"NYMEX","country":"US"}},
        {{"symbol":"AIR28","description":"A bond","type":"bond","source_id":"EURONEXT","country":"FR","isin":"{SEA}"}}
    ]}}"#
    );
    parse(&body).unwrap()
}

fn isins(found: &[Candidate]) -> Vec<&str> {
    found.iter().map(|c| c.isin.as_str()).collect()
}

#[test]
fn the_listing_on_the_exchange_of_xtb_comes_first() {
    let found = titles_among(hits(), "AIR.FR", "AIR");
    assert_eq!(isins(&found), [AIR, AAR]);
    assert_eq!(found[0].name, "Airbus SE");
    assert_eq!(isins(&titles_among(hits(), "AIR.US", "AIR")), [AAR, AIR]);
}

#[test]
fn neither_source_hides_the_other() {
    let of = |isins: &[&str]| {
        let found = isins.iter().map(|isin| Candidate {
            isin: (*isin).into(),
            name: String::new(),
        });
        found.collect::<Vec<_>>()
    };
    let all = alternate(of(&["A", "B", "C"]), of(&["D", "A"]));
    assert_eq!(isins(&all), ["A", "D", "B", "C"]);
}
