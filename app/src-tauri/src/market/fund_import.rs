//! The composition of a fund from a file of Vigie's own shape (PLAN-5 § 5.5 B): the whole
//! file is taken or none of it, for half a composition would mislead.

use crate::domain::stress::{Nature, Part, ROUNDING};

pub const HEADER: &str = "isin;name;weight;nature;sector;issuer_id";
const MAX_LINES: usize = 20_000;

#[derive(Debug, PartialEq)]
pub struct File {
    pub parts: Vec<Part>,
    /// Names the file does not tie to one security, and roundings.
    pub warnings: Vec<String>,
}

fn is_isin(text: &str) -> bool {
    text.len() == 12
        && text.chars().all(|c| c.is_ascii_alphanumeric())
        && text.chars().take(2).all(|c| c.is_ascii_alphabetic())
}

fn nature(text: &str) -> Option<Nature> {
    Some(match text.to_ascii_lowercase().as_str() {
        "equity" | "action" => Nature::Equity,
        "bond" | "obligation" => Nature::Bond,
        "cash" | "liquidités" => Nature::Cash,
        "derivative" | "dérivé" => Nature::Derivative,
        "fund" | "fonds" => Nature::Fund,
        "other" | "autre" => Nature::Other,
        _ => return None,
    })
}

fn text(value: &str, max: usize) -> Option<String> {
    let value: String = value.trim().chars().take(max).collect();
    (!value.is_empty()).then_some(value)
}

fn part(record: &csv::StringRecord) -> Result<Part, &'static str> {
    let field = |column: usize| record.get(column).unwrap_or_default().trim();
    let isin = field(0).to_ascii_uppercase();
    if !isin.is_empty() && !is_isin(&isin) {
        return Err("ISIN incorrect");
    }
    let name = text(field(1), 200).ok_or("nom vide")?;
    let weight: f64 = field(2)
        .replace(',', ".")
        .parse()
        .map_err(|_| "poids illisible")?;
    if !(weight.is_finite() && (0.0..=100.0 + ROUNDING * 100.0).contains(&weight)) {
        return Err("poids négatif ou supérieur à 100");
    }
    Ok(Part {
        isin: (!isin.is_empty()).then_some(isin),
        issuer: text(field(5), 60),
        name,
        // 4 in the file is four hundredths of the fund.
        weight: weight / 100.0,
        nature: nature(field(3))
            .ok_or("nature inconnue (equity, bond, cash, derivative, fund, other)")?,
        sector: text(field(4), 60),
    })
}

pub fn read(body: &str) -> Result<File, Vec<String>> {
    let body = body.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_reader(body.as_bytes());
    let headers = reader
        .headers()
        .map_err(|_| vec!["Fichier illisible.".to_string()])?;
    if headers.iter().collect::<Vec<_>>().join(";") != HEADER {
        return Err(vec![format!("La première ligne doit être : {HEADER}")]);
    }
    let (mut parts, mut errors) = (Vec::new(), Vec::new());
    for (index, record) in reader.records().enumerate() {
        let line = index + 2;
        match record
            .map_err(|_| "nombre de colonnes incorrect")
            .and_then(|record| part(&record))
        {
            Ok(found) => parts.push(found),
            Err(why) => errors.push(format!("Ligne {line} : {why}.")),
        }
        if parts.len() > MAX_LINES || errors.len() > 20 {
            break;
        }
    }
    if parts.len() > MAX_LINES {
        errors.push("Fichier trop long.".into());
    }
    let total: f64 = parts.iter().map(|part| part.weight).sum();
    if total > 1.0 + ROUNDING {
        errors.push(format!(
            "Les poids font {:.2} % : plus de 100 %, le fichier est refusé.",
            total * 100.0
        ));
    }
    if parts.is_empty() && errors.is_empty() {
        errors.push("Aucune ligne.".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut warnings = Vec::new();
    if total > 1.0 + 1e-9 {
        warnings.push(format!(
            "Les poids font {:.3} % : l'arrondi est retiré au prorata dans les calculs.",
            total * 100.0
        ));
    }
    let mut names: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        Default::default();
    for part in &parts {
        names
            .entry(part.name.to_lowercase())
            .or_default()
            .insert(part.isin.clone().unwrap_or_default());
    }
    warnings.extend(
        names
            .iter()
            .filter(|(_, isins)| isins.len() > 1)
            .take(10)
            .map(|(name, _)| {
                format!("« {name} » désigne plusieurs titres : aucun regroupement sans issuer_id.")
            }),
    );
    Ok(File { parts, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_percents_and_refuses_the_whole_file() {
        let file = read(&format!(
            "{HEADER}\nUS0000000002;Demo Corp;4;equity;Technologie;\n;Cash;1,5;cash;;\nUS0000000010;demo corp;2;action;;DEMO\n"
        ))
        .unwrap();
        assert!((file.parts[0].weight - 0.04).abs() < 1e-12);
        assert!((file.parts[1].weight - 0.015).abs() < 1e-12);
        assert_eq!(file.parts[2].issuer.as_deref(), Some("DEMO"));
        assert_eq!(file.warnings.len(), 1);
        let negative = read(&format!("{HEADER}\n;A;-1;equity;;\n;B;3;equity;;\n")).unwrap_err();
        assert!(negative[0].starts_with("Ligne 2"));
        assert!(read(&format!("{HEADER}\n;A;60;equity;;\n;B;40.2;equity;;\n")).is_err());
        let rounded = read(&format!("{HEADER}\n;A;60;equity;;\n;B;40.05;equity;;\n")).unwrap();
        assert_eq!(rounded.warnings.len(), 1);
        assert!(read(&format!("{HEADER}\nXX;A;1;equity;;\n")).is_err());
        assert!(read("isin;weight\n").is_err());
        assert!(read(&format!("{HEADER}\n")).is_err());
    }
}
