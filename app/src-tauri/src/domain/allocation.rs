//! The allocation against a target the user set (PLAN-6 § 5.3). The gaps are told in points and
//! in euros, never as something to buy or to sell.

use serde::{Deserialize, Serialize};

/// The label that gathers what the target does not name.
pub const OTHER: &str = "Autre";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Target {
    pub label: String,
    /// In percent.
    pub pct: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub label: String,
    pub value: f64,
    pub pct: f64,
    /// Absent for what no target can cover: the part that is not spread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_pts: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_eur: Option<f64>,
    pub outside: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub total: f64,
    /// Share of the value spread over known labels, from 0 to 1.
    pub coverage: f64,
    pub rows: Vec<Row>,
}

/// Checks a target before it is saved: labels once each, weights from 0 to 100, sum of 100.
pub fn check(targets: &[Target]) -> Result<(), String> {
    if targets.is_empty() {
        return Err("La cible est vide.".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for target in targets {
        let label = target.label.trim();
        if label.is_empty() || label.chars().count() > 80 {
            return Err("Un libellé doit compter de 1 à 80 caractères.".into());
        }
        if !seen.insert(label.to_owned()) {
            return Err(format!("« {label} » apparaît deux fois."));
        }
        if !target.pct.is_finite() || !(0.0..=100.0).contains(&target.pct) {
            return Err(format!(
                "Le poids de « {label} » doit rester entre 0 et 100 %."
            ));
        }
    }
    let sum: f64 = targets.iter().map(|target| target.pct).sum();
    if (sum - 100.0).abs() > 0.005 {
        return Err(format!("La somme fait {sum:.2} % au lieu de 100 %."));
    }
    Ok(())
}

/// `groups` are the labels of the Bilan with their values; `outside` the labels no target may
/// cover. Real labels that the target does not name go into « Autre » when it has one, else they
/// get a target of 0 %.
pub fn compare(
    groups: &[(String, f64)],
    outside: &[&str],
    targets: Option<&[Target]>,
) -> Comparison {
    let total: f64 = groups.iter().map(|(_, value)| value).sum();
    let pct = |value: f64| {
        if total > 0.0 {
            value / total * 100.0
        } else {
            0.0
        }
    };
    let is_outside = |label: &str| outside.contains(&label);
    let spread: f64 = groups
        .iter()
        .filter(|(label, _)| !is_outside(label))
        .map(|(_, value)| value)
        .sum();
    let coverage = if total > 0.0 { spread / total } else { 0.0 };

    let mut rows: Vec<Row> = Vec::new();
    let named =
        |label: &str| targets.is_some_and(|targets| targets.iter().any(|t| t.label == label));
    let has_other = named(OTHER);
    let mut other = 0.0;
    for (label, value) in groups {
        if is_outside(label) {
            continue;
        }
        if targets.is_some() && has_other && !named(label) {
            other += value;
            continue;
        }
        rows.push(Row {
            label: label.clone(),
            value: *value,
            pct: pct(*value),
            target: None,
            gap_pts: None,
            gap_eur: None,
            outside: false,
        });
    }
    if let Some(targets) = targets {
        for target in targets {
            if !rows.iter().any(|row| row.label == target.label) {
                let value = if target.label == OTHER { other } else { 0.0 };
                rows.push(Row {
                    label: target.label.clone(),
                    value,
                    pct: pct(value),
                    target: None,
                    gap_pts: None,
                    gap_eur: None,
                    outside: false,
                });
            }
        }
        for row in &mut rows {
            let wanted = targets
                .iter()
                .find(|target| target.label == row.label)
                .map_or(0.0, |target| target.pct);
            let gap = row.pct - wanted;
            row.target = Some(wanted);
            row.gap_pts = Some(gap);
            row.gap_eur = Some(gap / 100.0 * total);
        }
        // In the order of the target, then the rest.
        let place = |label: &str| {
            targets
                .iter()
                .position(|target| target.label == label)
                .unwrap_or(usize::MAX)
        };
        rows.sort_by_key(|row| place(&row.label));
    }
    for (label, value) in groups.iter().filter(|(label, _)| is_outside(label)) {
        rows.push(Row {
            label: label.clone(),
            value: *value,
            pct: pct(*value),
            target: None,
            gap_pts: None,
            gap_eur: None,
            outside: true,
        });
    }
    Comparison {
        total,
        coverage,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(label: &str, pct: f64) -> Target {
        Target {
            label: label.into(),
            pct,
        }
    }

    fn groups(items: &[(&str, f64)]) -> Vec<(String, f64)> {
        items
            .iter()
            .map(|(label, value)| ((*label).to_owned(), *value))
            .collect()
    }

    #[test]
    fn the_example_of_the_plan() {
        // PLAN-6 § 5.3: 50 000 €, target 70 / 20 / 10.
        let real = groups(&[
            ("ETF", 30_000.0),
            ("Actions", 12_000.0),
            ("Crypto", 8_000.0),
        ]);
        let wanted = [
            target("ETF", 70.0),
            target("Actions", 20.0),
            target("Crypto", 10.0),
        ];
        let found = compare(&real, &[], Some(&wanted));
        let gaps: Vec<(f64, f64)> = found
            .rows
            .iter()
            .map(|row| (row.gap_pts.unwrap(), row.gap_eur.unwrap()))
            .collect();
        for ((pts, eur), (want_pts, want_eur)) in
            gaps.iter()
                .zip([(-10.0, -5_000.0), (4.0, 2_000.0), (6.0, 3_000.0)])
        {
            assert!((pts - want_pts).abs() < 1e-9 && (eur - want_eur).abs() < 1e-6);
        }
        assert_eq!(found.coverage, 1.0);
    }

    #[test]
    fn the_part_not_spread_stays_apart() {
        let real = groups(&[("Technologie", 41_000.0), ("ETF (sans détail)", 9_000.0)]);
        let found = compare(
            &real,
            &["ETF (sans détail)"],
            Some(&[target("Technologie", 100.0)]),
        );
        assert!((found.coverage - 0.82).abs() < 1e-9);
        let last = found.rows.last().unwrap();
        assert!(last.outside && last.target.is_none() && last.gap_pts.is_none());
        assert!((found.rows[0].pct - 82.0).abs() < 1e-9);
    }

    #[test]
    fn labels_on_one_side_only() {
        let real = groups(&[("ETF", 60.0), ("Crypto", 40.0)]);
        // « Actions » is absent from the real side; « Crypto » from the target.
        let found = compare(
            &real,
            &[],
            Some(&[target("ETF", 50.0), target("Actions", 50.0)]),
        );
        let actions = found
            .rows
            .iter()
            .find(|row| row.label == "Actions")
            .unwrap();
        assert_eq!(actions.pct, 0.0);
        assert_eq!(actions.gap_pts, Some(-50.0));
        let crypto = found.rows.iter().find(|row| row.label == "Crypto").unwrap();
        assert_eq!(crypto.target, Some(0.0));
        // With « Autre », the label not named goes there.
        let with_other = compare(
            &real,
            &[],
            Some(&[target("ETF", 70.0), target(OTHER, 30.0)]),
        );
        let other = with_other
            .rows
            .iter()
            .find(|row| row.label == OTHER)
            .unwrap();
        assert_eq!(other.value, 40.0);
        assert!(!with_other.rows.iter().any(|row| row.label == "Crypto"));
    }

    #[test]
    fn an_empty_portfolio_divides_by_nothing() {
        let found = compare(&[], &[], Some(&[target("ETF", 100.0)]));
        assert_eq!(found.total, 0.0);
        assert_eq!(found.rows[0].gap_eur, Some(-0.0));
    }

    #[test]
    fn checks_a_target() {
        assert!(check(&[target("A", 60.0), target("B", 40.0)]).is_ok());
        assert!(check(&[target("A", 60.0), target("B", 30.0)]).is_err());
        assert!(check(&[target("A", 50.0), target("A", 50.0)]).is_err());
        assert!(check(&[target("A", 120.0), target("B", -20.0)]).is_err());
        assert!(check(&[]).is_err());
    }
}
