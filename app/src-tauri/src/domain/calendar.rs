//! The macro calendar (PLAN-5 § 4.3): files the user imports, in a simple CSV or in ICS.
//! Nothing of a file is executed, no link of it is followed.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;

pub const HEADER: &str = "date;time;timezone;zone;kind;title;url";
const MAX_EVENTS: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub uid: String,
    /// CPI, EMPLOYMENT, FOMC, ECB, HICP, UNEMPLOYMENT or OTHER.
    pub kind: &'static str,
    /// US, EA or OTHER.
    pub zone: &'static str,
    pub title: String,
    /// The date in the time zone of the source.
    pub local_date: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// Absent when the hour is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instant: Option<i64>,
    pub sequence: i64,
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Import {
    pub events: Vec<Event>,
    /// What was left out, and why.
    pub rejected: Vec<String>,
}

pub fn kind(text: &str) -> &'static str {
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    // The longest names first: "unemployment" holds "employment".
    if has(&["unemployment", "chômage", "chomage"]) {
        "UNEMPLOYMENT"
    } else if has(&["hicp", "ipch", "flash estimate"]) {
        "HICP"
    } else if has(&["consumer price", "cpi"]) {
        "CPI"
    } else if has(&["employment", "payroll", "emploi"]) {
        "EMPLOYMENT"
    } else if has(&["fomc", "federal reserve", "fed "]) || text == "fed" {
        "FOMC"
    } else if has(&["ecb", "bce", "governing council"]) {
        "ECB"
    } else {
        "OTHER"
    }
}

/// The kind written in the database, or OTHER.
pub fn kind_named(name: &str) -> &'static str {
    ["CPI", "EMPLOYMENT", "FOMC", "ECB", "HICP", "UNEMPLOYMENT"]
        .into_iter()
        .find(|known| *known == name)
        .unwrap_or("OTHER")
}

fn zone(text: &str) -> &'static str {
    match text.trim().to_ascii_uppercase().as_str() {
        "US" | "USA" => "US",
        "EA" | "EU" | "EZ" | "EURO" => "EA",
        _ => "OTHER",
    }
}

/// The zones feeds name in their own way.
fn timezone(name: &str) -> Option<Tz> {
    let name = name.trim().trim_matches('"');
    match name {
        "US-Eastern" | "US/Eastern" | "Eastern Standard Time" => Some(chrono_tz::America::New_York),
        "W. Europe Standard Time" | "Romance Standard Time" => Some(chrono_tz::Europe::Paris),
        _ => name.parse().ok(),
    }
}

/// The instant of a local time; `None` when that hour does not exist or happens twice.
fn instant(local: NaiveDateTime, tz: Tz) -> Option<i64> {
    tz.from_local_datetime(&local)
        .single()
        .map(|when| when.timestamp())
}

fn title(text: &str) -> String {
    text.trim().chars().take(200).collect()
}

/// The CSV of Vigie: `HEADER`, semicolons, ISO dates, `HH:MM`.
pub fn read_csv(text: &str) -> Result<Import, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_reader(text.as_bytes());
    let headers = reader.headers().map_err(|_| "Fichier illisible.")?;
    if headers.iter().collect::<Vec<_>>().join(";") != HEADER {
        return Err(format!("La première ligne doit être : {HEADER}"));
    }
    let mut import = Import::default();
    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        let Ok(record) = record else {
            import
                .rejected
                .push(format!("Ligne {line} : nombre de colonnes incorrect."));
            continue;
        };
        let field = |column: usize| record.get(column).unwrap_or_default().trim();
        match csv_event(&field) {
            Ok(event) => import.events.push(event),
            Err(why) => import.rejected.push(format!("Ligne {line} : {why}.")),
        }
        if import.events.len() > MAX_EVENTS {
            return Err("Fichier trop long.".into());
        }
    }
    Ok(import)
}

fn csv_event<'a>(field: &impl Fn(usize) -> &'a str) -> Result<Event, &'static str> {
    let local_date: NaiveDate = field(0).parse().map_err(|_| "date illisible")?;
    let (time, name) = (field(1), field(2));
    let tz = match name {
        "" => None,
        name => Some(timezone(name).ok_or("fuseau inconnu")?),
    };
    let instant = match (time, tz) {
        ("", _) => None,
        (_, None) => return Err("une heure demande son fuseau"),
        (time, Some(tz)) => {
            let time = NaiveTime::parse_from_str(time, "%H:%M").map_err(|_| "heure illisible")?;
            Some(instant(local_date.and_time(time), tz).ok_or("heure ambiguë ou inexistante")?)
        }
    };
    let zone = zone(field(3));
    let written = title(field(5));
    if written.is_empty() {
        return Err("titre vide");
    }
    let kind = kind(&format!("{} {written}", field(4)));
    let url = field(6);
    Ok(Event {
        uid: format!("{zone}|{local_date}|{written}"),
        kind,
        zone,
        title: written,
        local_date,
        timezone: tz.map(|tz| tz.name().to_owned()),
        instant,
        sequence: 0,
        cancelled: false,
        url: (url.starts_with("https://") && url.len() < 500).then(|| url.to_owned()),
    })
}

/// Lines of an ICS file, the folded ones joined again.
fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// `NAME;PARAM=value:text`, as name, parameters and text. The colon of a quoted parameter
/// does not end them.
fn property(line: &str) -> Option<(&str, &str, &str)> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(at, character)| {
        if character == '"' {
            quoted = !quoted;
        }
        (character == ':' && !quoted).then_some(at)
    })?;
    let (head, text) = (&line[..colon], &line[colon + 1..]);
    let (name, parameters) = head.split_once(';').unwrap_or((head, ""));
    Some((name, parameters, text))
}

fn parameter<'a>(parameters: &'a str, name: &str) -> Option<&'a str> {
    parameters
        .split(';')
        .filter_map(|one| one.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

fn unescaped(text: &str) -> String {
    text.replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

#[derive(Default)]
struct Draft {
    uid: String,
    title: String,
    sequence: i64,
    cancelled: bool,
    recurring: bool,
    date: Option<NaiveDate>,
    timezone: Option<String>,
    instant: Option<i64>,
}

fn start(draft: &mut Draft, parameters: &str, text: &str) {
    if parameter(parameters, "VALUE") == Some("DATE") || text.len() == 8 {
        draft.date = NaiveDate::parse_from_str(text, "%Y%m%d").ok();
        return;
    }
    if let Some(utc) = text.strip_suffix('Z') {
        if let Ok(when) = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S") {
            let when: DateTime<Utc> = Utc.from_utc_datetime(&when);
            draft.date = Some(when.date_naive());
            draft.timezone = Some("UTC".into());
            draft.instant = Some(when.timestamp());
        }
        return;
    }
    let Ok(local) = NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%S") else {
        return;
    };
    draft.date = Some(local.date());
    // A time without a known zone says nothing sure: the hour stays to be confirmed.
    if let Some(tz) = parameter(parameters, "TZID").and_then(timezone) {
        draft.timezone = Some(tz.name().to_owned());
        draft.instant = instant(local, tz);
    }
}

/// The events of an ICS file. `zone` is the one of the whole file, chosen by the user.
pub fn read_ics(text: &str, of_zone: &str) -> Result<Import, String> {
    let lines = unfolded(text);
    if !lines.iter().any(|line| line.trim() == "BEGIN:VCALENDAR")
        || !lines.iter().any(|line| line.trim() == "END:VCALENDAR")
    {
        return Err("Ce n'est pas un calendrier ICS complet.".into());
    }
    let mut import = Import::default();
    let mut draft: Option<Draft> = None;
    // Inside an alarm or any block within an event, properties are not those of the event.
    let mut nested = 0;
    let cancels_all = lines.iter().any(|line| line.trim() == "METHOD:CANCEL");
    for line in &lines {
        let Some((name, parameters, text)) = property(line.trim_end()) else {
            continue;
        };
        match (name.to_ascii_uppercase().as_str(), text) {
            ("BEGIN", "VEVENT") => draft = Some(Draft::default()),
            ("BEGIN", _) if draft.is_some() => nested += 1,
            ("END", "VEVENT") => {
                let Some(found) = draft.take() else { continue };
                finish(found, of_zone, cancels_all, &mut import);
                if import.events.len() > MAX_EVENTS {
                    return Err("Calendrier trop long.".into());
                }
            }
            ("END", _) if draft.is_some() => nested -= 1,
            (name, text) if nested == 0 => {
                let Some(draft) = draft.as_mut() else {
                    continue;
                };
                match name {
                    "UID" => draft.uid = text.chars().take(300).collect(),
                    "SUMMARY" => draft.title = title(&unescaped(text)),
                    "SEQUENCE" => draft.sequence = text.trim().parse().unwrap_or(0),
                    "STATUS" => draft.cancelled = text.trim() == "CANCELLED",
                    "RRULE" | "RDATE" => draft.recurring = true,
                    "DTSTART" => start(draft, parameters, text.trim()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(import)
}

fn finish(draft: Draft, of_zone: &str, cancels_all: bool, import: &mut Import) {
    let named = if draft.title.is_empty() {
        "un événement".to_owned()
    } else {
        format!("« {} »", draft.title)
    };
    let Some(local_date) = draft.date else {
        import
            .rejected
            .push(format!("Sans date lisible : {named}."));
        return;
    };
    if draft.uid.is_empty() || draft.title.is_empty() {
        import
            .rejected
            .push(format!("Sans identifiant ou sans titre : {named}."));
        return;
    }
    if draft.recurring {
        import
            .rejected
            .push(format!("Récurrence non traitée : {named}."));
        return;
    }
    import.events.push(Event {
        kind: kind(&draft.title),
        zone: zone(of_zone),
        uid: draft.uid,
        title: draft.title,
        local_date,
        timezone: draft.timezone,
        instant: draft.instant,
        sequence: draft.sequence,
        cancelled: draft.cancelled || cancels_all,
        url: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    fn ics(events: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n")
    }

    #[test]
    fn keeps_the_hour_of_the_source_across_both_clock_changes() {
        // 2027: the United States moved their clocks on 14 March, Europe on the 28th.
        let text = ics(
            "BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=US-Eastern:20270310T083000\r\nSUMMARY:Consumer Price Index\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:b\r\nDTSTART;TZID=America/New_York:20270318T083000\r\nSUMMARY:Employment \r\n Situation\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:c\r\nDTSTART:20270402T123000Z\r\nSUMMARY:Unemployment\\, euro area\r\nBEGIN:VALARM\r\nSUMMARY:not this\r\nEND:VALARM\r\nEND:VEVENT\r\n",
        );
        let found = read_ics(&text, "US").unwrap();
        assert!(found.rejected.is_empty(), "{:?}", found.rejected);
        let events = &found.events;
        assert_eq!(events[0].instant, Some(at("2027-03-10T14:30:00+01:00")));
        assert_eq!(events[1].instant, Some(at("2027-03-18T13:30:00+01:00")));
        assert_eq!(events[1].title, "Employment Situation");
        assert_eq!(events[1].kind, "EMPLOYMENT");
        assert_eq!(events[2].kind, "UNEMPLOYMENT");
        assert_eq!(events[2].title, "Unemployment, euro area");
    }

    #[test]
    fn leaves_the_hour_to_confirm_and_reads_cancellations() {
        let text = ics(
            "BEGIN:VEVENT\r\nUID:day\r\nDTSTART;VALUE=DATE:20270115\r\nSUMMARY:FOMC\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:floating\r\nDTSTART:20270115T140000\r\nSUMMARY:CPI\r\nSTATUS:CANCELLED\r\nSEQUENCE:3\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:again\r\nDTSTART:20270115T140000Z\r\nRRULE:FREQ=MONTHLY\r\nSUMMARY:CPI\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nDTSTART:20270115T140000Z\r\nSUMMARY:no uid\r\nEND:VEVENT\r\n",
        );
        let found = read_ics(&text, "EA").unwrap();
        assert_eq!(found.events.len(), 2);
        assert_eq!(found.events[0].instant, None);
        assert_eq!(found.events[0].zone, "EA");
        assert!(found.events[1].cancelled && found.events[1].instant.is_none());
        assert_eq!(found.events[1].sequence, 3);
        assert_eq!(found.rejected.len(), 2);
        assert!(read_ics("BEGIN:VCALENDAR\r\n", "US").is_err());
        assert!(read_ics("<html></html>", "US").is_err());
    }

    #[test]
    fn reads_the_simple_csv_line_by_line() {
        let text = format!(
            "{HEADER}\n\
             2027-01-13;08:30;America/New_York;US;cpi;Prix à la consommation;https://example.com/cpi\n\
             2027-01-28;;;EA;ecb;Décision de la BCE;javascript:alert(1)\n\
             2027-02-30;;;US;cpi;Faux jour;\n\
             2027-02-01;08:30;;US;cpi;Heure sans fuseau;\n"
        );
        let found = read_csv(&text).unwrap();
        assert_eq!(found.events.len(), 2);
        assert_eq!(
            found.events[0].instant,
            Some(at("2027-01-13T14:30:00+01:00"))
        );
        assert_eq!(found.events[0].kind, "CPI");
        assert_eq!(found.events[1].kind, "ECB");
        assert_eq!(found.events[1].url, None, "only an https link is kept");
        assert_eq!(found.rejected.len(), 2);
        assert!(found.rejected[0].starts_with("Ligne 4"));
        assert!(read_csv("date;title\n").is_err());
    }
}
