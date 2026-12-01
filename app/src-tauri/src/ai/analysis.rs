//! The tool `publier_analyse` (§ 7.8): its definition, the reading of the answer and the
//! check of what Claude published (§ 6.3 f). Nothing Claude gives is drawn without a check.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::{ApiResponse, Claude, Request, Tally};
use crate::error::AppError;

pub const TOOL_NAME: &str = "publier_analyse";
pub const NOT_PUBLISHED: &str = "Claude n'a pas publié d'analyse. Réessaie.";
const RETRY_MESSAGE: &str = "Publie maintenant ton analyse avec l'outil publier_analyse.";
const TEXT_MAX: usize = 600;
const THESIS_MAX: usize = 1500;
/// A level must be between half and twice the last close.
const LEVEL_MIN: f64 = 0.5;
const LEVEL_MAX: f64 = 2.0;
/// A date is moved to the nearest trading day when it is at most this far from it.
const DATE_MAX_GAP_DAYS: i64 = 3;

pub(crate) const DESCRIPTION: &str = "Publie l'analyse technique dans la fiche du titre. \
verdict.texte : une phrase de 140 caractères au plus. \
verdict.ton : positif, prudent ou negatif. \
these : un paragraphe de 4 à 6 phrases. \
contexte : 3 à 5 thèmes, chacun porteur, frein ou neutre. \
agenda.quand : une date courte, par exemple « Jeu. 11/12 ». \
sources : les pages consultées, avec leur adresse https. \
niveaux : 2 à 6 niveaux, chacun avec un libellé en minuscules et un type objectif, plafond, plancher ou invalidation. \
scenarios : 2 à 4 scénarios, chacun avec une condition du type « Au-dessus de 58,24 » et sa lecture. \
figure.nom : le nom de la figure, vide s'il n'y en a pas ; la section affiche alors « Pas de figure nette en ce moment. ». \
figure.lignes et figure.points : dates au format AAAA-MM-JJ, de bougies fournies, avec des prix qui sont des hauts ou des bas de ces bougies. \
fibo : le mouvement en cours, prix1 au début et prix2 à la fin, dates au format AAAA-MM-JJ. \
lectures : une phrase par graphique.";

// ---- The tool ----

fn string() -> Value {
    json!({ "type": "string" })
}

fn number() -> Value {
    json!({ "type": "number" })
}

fn choice(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

/// An object whose properties are all required and that accepts no other (§ 7.8).
pub(crate) fn object(properties: &[(&str, Value)]) -> Value {
    let names: Vec<&str> = properties.iter().map(|(name, _)| *name).collect();
    let map: serde_json::Map<String, Value> = properties
        .iter()
        .map(|(name, schema)| ((*name).to_owned(), schema.clone()))
        .collect();
    json!({
        "type": "object",
        "properties": map,
        "required": names,
        "additionalProperties": false
    })
}

fn list(item: Value) -> Value {
    json!({ "type": "array", "items": item })
}

/// The definition sent to the API: only types and enumerations in the schema, the details
/// in the description.
pub fn tool_definition() -> Value {
    let bounds = object(&[
        ("date1", string()),
        ("prix1", number()),
        ("date2", string()),
        ("prix2", number()),
    ]);
    let schema = object(&[
        (
            "verdict",
            object(&[
                ("texte", string()),
                ("ton", choice(&["positif", "prudent", "negatif"])),
            ]),
        ),
        ("these", string()),
        (
            "contexte",
            list(object(&[
                ("theme", string()),
                ("effet", choice(&["porteur", "frein", "neutre"])),
                ("texte", string()),
            ])),
        ),
        (
            "agenda",
            list(object(&[("quand", string()), ("quoi", string())])),
        ),
        (
            "sources",
            list(object(&[("titre", string()), ("url", string())])),
        ),
        (
            "niveaux",
            list(object(&[
                ("prix", number()),
                ("libelle", string()),
                (
                    "type",
                    choice(&["objectif", "plafond", "plancher", "invalidation"]),
                ),
            ])),
        ),
        (
            "scenarios",
            list(object(&[("condition", string()), ("lecture", string())])),
        ),
        (
            "figure",
            object(&[
                ("nom", string()),
                ("lignes", list(bounds.clone())),
                (
                    "points",
                    list(object(&[("date", string()), ("prix", number())])),
                ),
            ]),
        ),
        ("fibo", bounds),
        (
            "lectures",
            object(&[
                ("niveaux", string()),
                ("cours", string()),
                ("figure", string()),
                ("fibo", string()),
                ("macd", string()),
                ("rsi", string()),
                ("stochastique", string()),
                ("unites", string()),
                ("saisonnalite", string()),
            ]),
        ),
    ]);
    json!({
        "name": TOOL_NAME,
        "description": DESCRIPTION,
        "strict": true,
        "input_schema": schema
    })
}

// ---- What Claude published ----

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verdict {
    pub texte: String,
    pub ton: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub theme: String,
    pub effet: String,
    pub texte: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgendaItem {
    pub quand: String,
    pub quoi: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reference {
    pub titre: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Level {
    pub prix: f64,
    pub libelle: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scenario {
    pub condition: String,
    pub lecture: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    pub date1: String,
    pub prix1: f64,
    pub date2: String,
    pub prix2: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub date: String,
    pub prix: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Figure {
    pub nom: String,
    pub lignes: Vec<Segment>,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Readings {
    pub niveaux: String,
    pub cours: String,
    pub figure: String,
    pub fibo: String,
    pub macd: String,
    pub rsi: String,
    pub stochastique: String,
    pub unites: String,
    pub saisonnalite: String,
}

/// The analysis, as published by Claude and then checked. Kept as JSON in
/// `ai_analyses.text`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Analysis {
    pub verdict: Verdict,
    pub these: String,
    pub contexte: Vec<Theme>,
    pub agenda: Vec<AgendaItem>,
    pub sources: Vec<Reference>,
    pub niveaux: Vec<Level>,
    pub scenarios: Vec<Scenario>,
    pub figure: Figure,
    /// Absent when its bounds were not usable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fibo: Option<Segment>,
    pub lectures: Readings,
}

// ---- Check ----

/// The candles against which the published prices and dates are checked.
pub struct Chart {
    /// `(day, high, low)`, oldest first.
    pub days: Vec<(NaiveDate, f64, f64)>,
    pub atr: Option<f64>,
    pub last_close: f64,
}

impl Chart {
    /// The nearest trading day, at most 3 days away; the earlier one when two are as near.
    fn nearest_day(&self, date: &str) -> Option<usize> {
        let target: NaiveDate = date.trim().parse().ok()?;
        let mut best: Option<(i64, usize)> = None;
        for (index, (day, _, _)) in self.days.iter().enumerate() {
            let gap = (*day - target).num_days().abs();
            if gap <= DATE_MAX_GAP_DAYS && best.is_none_or(|(known, _)| gap < known) {
                best = Some((gap, index));
            }
        }
        best.map(|(_, index)| index)
    }

    /// A date and a price put on a candle: the day of the nearest candle, and the high or the
    /// low of it when the price is at most 1 ATR away (the magnet). Otherwise nothing.
    fn magnet(&self, date: &str, price: f64) -> Option<(String, f64)> {
        let (day, high, low) = self.days[self.nearest_day(date)?];
        let tolerance = self.atr.unwrap_or(self.last_close * 0.02);
        let found = if (price - high).abs() <= (price - low).abs() {
            high
        } else {
            low
        };
        ((price - found).abs() <= tolerance).then(|| (day.to_string(), found))
    }
}

fn clip(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// Corrects what Claude published (§ 6.3 f): what cannot be drawn is dropped.
pub fn check(input: &Value, chart: &Chart) -> Result<Analysis, AppError> {
    let mut analysis: Analysis = serde_json::from_value(input.clone())
        .map_err(|_| AppError::Invalid(NOT_PUBLISHED.to_owned()))?;
    let text = |value: &str| clip(value, TEXT_MAX);

    analysis.verdict.texte = text(&analysis.verdict.texte);
    if !["positif", "prudent", "negatif"].contains(&analysis.verdict.ton.as_str()) {
        analysis.verdict.ton = "prudent".to_owned();
    }
    analysis.these = clip(&analysis.these, THESIS_MAX);
    for theme in &mut analysis.contexte {
        theme.theme = text(&theme.theme);
        theme.texte = text(&theme.texte);
        if !["porteur", "frein", "neutre"].contains(&theme.effet.as_str()) {
            theme.effet = "neutre".to_owned();
        }
    }
    for item in &mut analysis.agenda {
        item.quand = text(&item.quand);
        item.quoi = text(&item.quoi);
    }
    analysis
        .sources
        .retain(|source| source.url.starts_with("https://"));
    for source in &mut analysis.sources {
        source.titre = text(&source.titre);
    }
    analysis.niveaux.retain(|level| {
        level.prix >= chart.last_close * LEVEL_MIN
            && level.prix <= chart.last_close * LEVEL_MAX
            && ["objectif", "plafond", "plancher", "invalidation"].contains(&level.kind.as_str())
    });
    for level in &mut analysis.niveaux {
        level.libelle = text(&level.libelle);
    }
    for scenario in &mut analysis.scenarios {
        scenario.condition = text(&scenario.condition);
        scenario.lecture = text(&scenario.lecture);
    }

    analysis.figure.nom = text(&analysis.figure.nom);
    analysis.figure.lignes = analysis
        .figure
        .lignes
        .iter()
        .filter_map(|line| {
            let (date1, prix1) = chart.magnet(&line.date1, line.prix1)?;
            let (date2, prix2) = chart.magnet(&line.date2, line.prix2)?;
            Some(Segment {
                date1,
                prix1,
                date2,
                prix2,
            })
        })
        .collect();
    analysis.figure.points = analysis
        .figure
        .points
        .iter()
        .filter_map(|point| {
            let (date, prix) = chart.magnet(&point.date, point.prix)?;
            Some(Point { date, prix })
        })
        .collect();
    analysis.fibo = analysis.fibo.as_ref().and_then(|fibo| {
        let (date1, prix1) = chart.magnet(&fibo.date1, fibo.prix1)?;
        let (date2, prix2) = chart.magnet(&fibo.date2, fibo.prix2)?;
        (prix1 != prix2).then_some(Segment {
            date1,
            prix1,
            date2,
            prix2,
        })
    });

    let readings = &mut analysis.lectures;
    for reading in [
        &mut readings.niveaux,
        &mut readings.cours,
        &mut readings.figure,
        &mut readings.fibo,
        &mut readings.macd,
        &mut readings.rsi,
        &mut readings.stochastique,
        &mut readings.unites,
        &mut readings.saisonnalite,
    ] {
        *reading = text(reading);
    }
    Ok(analysis)
}

// ---- Reading the answer ----

/// The input of the last call of the tool, over all the answers of a request.
pub fn find_publication(responses: &[ApiResponse]) -> Option<Value> {
    responses
        .iter()
        .flat_map(|response| response.blocks("tool_use"))
        .filter(|block| block["name"].as_str() == Some(TOOL_NAME))
        .last()
        .map(|block| block["input"].clone())
}

/// Sends the request and returns what Claude published. When the answer ends without the
/// call, the request is sent once more with the answer and a reminder (§ 7.8).
pub async fn publish(
    claude: &Claude,
    key: &str,
    request: &Request,
    tally: &mut Tally,
) -> Result<(Value, Vec<ApiResponse>), AppError> {
    let mut responses = claude.complete(key, request, tally).await?;
    if let Some(input) = find_publication(&responses) {
        return Ok((input, responses));
    }
    let ended = responses
        .last()
        .is_some_and(|response| response.stopped_for("end_turn"));
    if !ended {
        return Err(AppError::Invalid(NOT_PUBLISHED.to_owned()));
    }
    let mut messages = request.messages.clone();
    messages.extend(
        responses
            .iter()
            .filter(|response| !response.content.is_empty())
            .map(ApiResponse::assistant_message),
    );
    messages.push(json!({ "role": "user", "content": RETRY_MESSAGE }));
    let again = claude
        .complete(
            key,
            &Request {
                model: request.model.clone(),
                system: request.system,
                effort: request.effort,
                max_tokens: request.max_tokens,
                tools: request.tools.clone(),
                messages,
            },
            tally,
        )
        .await?;
    let found = find_publication(&again);
    responses.extend(again);
    found
        .map(|input| (input, responses))
        .ok_or_else(|| AppError::Invalid(NOT_PUBLISHED.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::test_support::serve;
    use crate::ai::{with_web_search, MAX_TOKENS, OPUS};
    use crate::db::Db;
    use crate::error::ErrorLog;

    fn day(year: i32, month: u32, number: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, number).unwrap()
    }

    /// Weekdays of the week of 2026-11-23, high 102 and low 98 each.
    fn chart() -> Chart {
        Chart {
            days: (23..=27)
                .map(|number| (day(2026, 11, number), 102.0, 98.0))
                .collect(),
            atr: Some(2.0),
            last_close: 100.0,
        }
    }

    fn published() -> Value {
        json!({
            "verdict": { "texte": "Tendance intacte", "ton": "positif" },
            "these": "Une thèse.",
            "contexte": [{ "theme": "Pétrole", "effet": "porteur", "texte": "Le Brent monte." }],
            "agenda": [{ "quand": "Jeu. 11/12", "quoi": "BCE" }],
            "sources": [
                { "titre": "Sûre", "url": "https://exemple.fr/a" },
                { "titre": "Pas sûre", "url": "http://exemple.fr/b" }
            ],
            "niveaux": [
                { "prix": 105.0, "libelle": "plafond", "type": "plafond" },
                { "prix": 300.0, "libelle": "trop haut", "type": "objectif" }
            ],
            "scenarios": [{ "condition": "Au-dessus de 105", "lecture": "Reprise." }],
            "figure": {
                "nom": "triangle",
                "lignes": [{ "date1": "2026-11-23", "prix1": 98.5,
                             "date2": "2026-11-27", "prix2": 101.0 }],
                "points": [{ "date": "2026-11-28", "prix": 98.0 },
                           { "date": "2026-11-24", "prix": 110.0 }]
            },
            "fibo": { "date1": "2026-11-23", "prix1": 102.0, "date2": "2026-11-25", "prix2": 98.0 },
            "lectures": { "niveaux": "n", "cours": "c", "figure": "f", "fibo": "b", "macd": "m",
                          "rsi": "r", "stochastique": "s", "unites": "u", "saisonnalite": "z" }
        })
    }

    #[test]
    fn the_tool_is_strict_and_every_object_is_closed() {
        let tool = tool_definition();
        assert_eq!(tool["name"], "publier_analyse");
        assert_eq!(tool["strict"], true);
        assert!(tool["description"]
            .as_str()
            .unwrap()
            .starts_with("Publie l'analyse technique dans la fiche du titre."));
        fn visit(schema: &Value, path: &str) {
            if schema["type"] == "object" {
                assert_eq!(schema["additionalProperties"], false, "{path}");
                let properties: Vec<&String> =
                    schema["properties"].as_object().unwrap().keys().collect();
                let required: Vec<&str> = schema["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|name| name.as_str().unwrap())
                    .collect();
                assert_eq!(properties.len(), required.len(), "{path}");
                for name in properties {
                    assert!(required.contains(&name.as_str()), "{path}.{name}");
                    visit(&schema["properties"][name], &format!("{path}.{name}"));
                }
            } else if schema["type"] == "array" {
                visit(&schema["items"], &format!("{path}[]"));
            }
        }
        visit(&tool["input_schema"], "input_schema");
        // Only types and enumerations: no annotation in the schema.
        let text = tool["input_schema"].to_string();
        assert!(!text.contains("description") && !text.contains("minItems"));
        assert_eq!(
            tool["input_schema"]["properties"]["verdict"]["properties"]["ton"]["enum"],
            json!(["positif", "prudent", "negatif"])
        );
        assert_eq!(
            tool["input_schema"]["properties"]["figure"]["properties"]["lignes"]["items"]
                ["properties"]["prix1"]["type"],
            "number"
        );
        assert_eq!(
            tool["input_schema"]["required"].as_array().unwrap().len(),
            10
        );
    }

    #[test]
    fn drops_a_level_at_three_times_the_price() {
        let analysis = check(&published(), &chart()).unwrap();
        assert_eq!(analysis.niveaux.len(), 1);
        assert_eq!(analysis.niveaux[0].libelle, "plafond");
    }

    #[test]
    fn moves_a_point_dated_on_a_saturday_to_the_friday() {
        let analysis = check(&published(), &chart()).unwrap();
        // 2026-11-28 is a Saturday: the nearest candle is the Friday 27.
        assert_eq!(
            analysis.figure.points,
            [Point {
                date: "2026-11-27".into(),
                prix: 98.0
            }]
        );
        // The price of the line was brought to the low of its candle.
        assert_eq!(analysis.figure.lignes[0].prix1, 98.0);
        assert_eq!(analysis.figure.lignes[0].prix2, 102.0);
    }

    #[test]
    fn drops_a_point_five_atr_away_from_its_candle() {
        let mut input = published();
        // 5 ATR (10) above the high of 102 is 112; the point at 110 is 8 away.
        input["figure"]["points"] = json!([{ "date": "2026-11-24", "prix": 112.0 }]);
        let analysis = check(&input, &chart()).unwrap();
        assert!(analysis.figure.points.is_empty());
        // At 1 ATR (2) from the high it stays and goes on the high.
        input["figure"]["points"] = json!([{ "date": "2026-11-24", "prix": 103.9 }]);
        let analysis = check(&input, &chart()).unwrap();
        assert_eq!(analysis.figure.points[0].prix, 102.0);
    }

    #[test]
    fn drops_a_date_that_is_more_than_three_days_from_any_candle() {
        let mut input = published();
        input["figure"]["points"] = json!([{ "date": "2026-12-05", "prix": 100.0 }]);
        assert!(check(&input, &chart()).unwrap().figure.points.is_empty());
    }

    #[test]
    fn drops_a_source_that_is_not_https() {
        let analysis = check(&published(), &chart()).unwrap();
        assert_eq!(
            analysis.sources,
            [Reference {
                titre: "Sûre".into(),
                url: "https://exemple.fr/a".into()
            }]
        );
    }

    #[test]
    fn keeps_the_fibonacci_bounds_unless_they_are_equal() {
        let analysis = check(&published(), &chart()).unwrap();
        let fibo = analysis.fibo.unwrap();
        assert_eq!((fibo.prix1, fibo.prix2), (102.0, 98.0));
        let mut input = published();
        input["fibo"] = json!({ "date1": "2026-11-23", "prix1": 102.0,
                                "date2": "2026-11-24", "prix2": 102.0 });
        assert!(check(&input, &chart()).unwrap().fibo.is_none());
        // A bound at 5 ATR from its candle drops the whole movement.
        input["fibo"] = json!({ "date1": "2026-11-23", "prix1": 150.0,
                                "date2": "2026-11-24", "prix2": 98.0 });
        assert!(check(&input, &chart()).unwrap().fibo.is_none());
    }

    #[test]
    fn cuts_the_texts() {
        let mut input = published();
        input["these"] = json!("é".repeat(2000));
        input["lectures"]["rsi"] = json!("é".repeat(700));
        input["verdict"]["ton"] = json!("inconnu");
        let analysis = check(&input, &chart()).unwrap();
        assert_eq!(analysis.these.chars().count(), 1500);
        assert_eq!(analysis.lectures.rsi.chars().count(), 600);
        assert_eq!(analysis.verdict.ton, "prudent");
    }

    #[test]
    fn the_checked_analysis_survives_a_round_trip_through_json() {
        let analysis = check(&published(), &chart()).unwrap();
        let text = serde_json::to_string(&analysis).unwrap();
        let back: Analysis = serde_json::from_str(&text).unwrap();
        assert_eq!(back, analysis);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["niveaux"][0]["type"], "plafond");
        assert!(check(&json!("nope"), &chart()).is_err());
    }

    fn answer(stop: &str, content: Value) -> (u16, String) {
        (
            200,
            json!({ "model": OPUS, "stop_reason": stop, "content": content,
                    "usage": { "input_tokens": 10, "output_tokens": 5 } })
            .to_string(),
        )
    }

    fn request() -> Request {
        Request {
            model: OPUS.to_owned(),
            system: Some("consigne"),
            effort: "high",
            max_tokens: MAX_TOKENS,
            tools: with_web_search(vec![tool_definition()], true, 8),
            messages: vec![json!({ "role": "user", "content": "Analyse ce titre." })],
        }
    }

    async fn claude(replies: Vec<(u16, String)>) -> (Claude, crate::ai::test_support::Mock) {
        let mock = serve(replies).await;
        let db = Db::open_in_memory().unwrap();
        (
            Claude::with_url(ErrorLog::new(db, || {}), &mock.url).unwrap(),
            mock,
        )
    }

    #[tokio::test]
    async fn reads_the_call_of_the_tool() {
        let (claude, mock) = claude(vec![answer(
            "tool_use",
            json!([
                { "type": "text", "text": "Voilà." },
                { "type": "tool_use", "id": "t1", "name": "publier_analyse", "input": published() }
            ]),
        )])
        .await;
        let (input, _) = publish(&claude, "k", &request(), &mut Tally::default())
            .await
            .unwrap();
        assert_eq!(input["verdict"]["ton"], "positif");
        let body: Value = serde_json::from_str(&mock.requests.lock().unwrap()[0].1).unwrap();
        assert_eq!(body["tools"][0]["name"], "publier_analyse");
        assert_eq!(body["tools"][0]["strict"], true);
        assert_eq!(body["tools"][1]["name"], "web_search");
    }

    #[tokio::test]
    async fn asks_once_more_when_the_answer_has_no_call() {
        let (claude, mock) = claude(vec![
            answer(
                "end_turn",
                json!([{ "type": "text", "text": "Je réfléchis." }]),
            ),
            answer(
                "tool_use",
                json!([{ "type": "tool_use", "id": "t1", "name": "publier_analyse",
                         "input": published() }]),
            ),
        ])
        .await;
        let mut tally = Tally::default();
        let (input, responses) = publish(&claude, "k", &request(), &mut tally).await.unwrap();
        assert_eq!(input["these"], "Une thèse.");
        assert_eq!(responses.len(), 2);
        assert_eq!(tally.input_tokens, 20);
        let requests = mock.requests.lock().unwrap();
        let second: Value = serde_json::from_str(&requests[1].1).unwrap();
        let messages = second["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["content"][0]["text"], "Je réfléchis.");
        assert_eq!(messages[2]["role"], "user");
        assert_eq!(
            messages[2]["content"],
            "Publie maintenant ton analyse avec l'outil publier_analyse."
        );
    }

    #[tokio::test]
    async fn fails_when_there_is_still_no_call() {
        let silent = answer("end_turn", json!([{ "type": "text", "text": "..." }]));
        let (claude, mock) = claude(vec![silent.clone(), silent]).await;
        let error = publish(&claude, "k", &request(), &mut Tally::default())
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Claude n'a pas publié d'analyse. Réessaie."
        );
        // Only one more request, not a loop.
        assert_eq!(mock.requests.lock().unwrap().len(), 2);
    }
}
