//! What a finished year puts in the tax return (PLAN-4 § 5.9 d). The boxes, lines and labels
//! are those of the forms of the 2025 income, validated in `docs/a-valider.md` (lot 44).

use chrono::NaiveDate;
use serde::Serialize;

use crate::domain::tax::{CryptoSale, TaxYear, DIVIDENDS_CTO, INTERESTS};

/// Income year of the forms the numbers were read in.
const FORMS_YEAR: i32 = 2025;
const HALF_CENT: f64 = 0.005;

const TRADE_REPUBLIC: &str = "Trade Republic";
const INTRO: &str = "Aide indicative. Compare avec l'IFU ou les documents fiscaux de Trade Republic, s'il y en a, avant de déclarer.";
const OTHER_YEAR: &str =
    "Cases relevées dans les notices des revenus 2025 : vérifie-les pour une autre année.";
const REMINDER: &str = "Les comptes ouverts hors de France se déclarent sur le formulaire 3916 (et 3916-bis pour un compte d'actifs numériques). Vérifie si c'est ton cas, et coche alors la case 8UU de la 2042.";
const EXEMPT: &str =
    "Cessions de 305 € au plus dans l'année : exonérées. La 2086 reste à joindre à la déclaration.";
const CMV: &str = "Si tu es dispensé de la 2074, ces montants se reportent sur la fiche 2074-CMV.";

/// One box of the 2042 or of the 2042-C.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoxLine {
    pub case: &'static str,
    pub form: &'static str,
    /// Official label.
    pub label: &'static str,
    /// What Vigie puts in it.
    pub content: &'static str,
    /// `None`: Vigie cannot know it, it is to be read on the IFU.
    pub amount: Option<f64>,
}

/// A disposal, one column of the 2086.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Disposal {
    pub day: NaiveDate,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormLine {
    /// Empty for the result of a disposal, which the form does not number.
    pub number: &'static str,
    pub label: &'static str,
    /// One value per disposal.
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Total {
    pub number: &'static str,
    pub label: &'static str,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Form2086 {
    pub sales: Vec<Disposal>,
    /// Label of line 211, the date of each disposal.
    pub date_label: &'static str,
    pub lines: Vec<FormLine>,
    pub totals: Vec<Total>,
    pub note: Option<&'static str>,
}

/// A line of the 2074 about the losses of earlier years.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CarryLine {
    pub number: &'static str,
    pub label: String,
    /// Year the loss comes from, when the line is detailed by year.
    pub year: Option<i32>,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Form2074 {
    pub lines: Vec<CarryLine>,
    pub note: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Declaration {
    pub year: i32,
    pub intro: String,
    /// The broker the figures come from, for the texts of the export.
    #[serde(skip)]
    pub broker: String,
    /// For another year than that of the forms.
    pub other_year: Option<&'static str>,
    pub boxes: Vec<BoxLine>,
    /// Tax withheld on the dividends of the CTO and on the interest, of unknown nature.
    pub withheld: Option<f64>,
    pub form2086: Option<Form2086>,
    pub form2074: Option<Form2074>,
    /// About the accounts held abroad (3916).
    pub reminder: &'static str,
}

fn boxes(tax: &TaxYear) -> Vec<BoxLine> {
    let summary = &tax.summary;
    let income = tax
        .income
        .iter()
        .any(|line| line.label == DIVIDENDS_CTO || line.label == INTERESTS);
    let mut boxes = Vec::new();
    let mut push = |case, form, label, content, amount| {
        boxes.push(BoxLine {
            case,
            form,
            label,
            content,
            amount,
        })
    };
    if summary.dividends_gross > HALF_CENT {
        push(
            "2DC",
            "2042",
            "Revenus des actions et parts (abattement de 40 % si option barème)",
            "Dividendes bruts du CTO, jamais ceux du PEA",
            Some(summary.dividends_gross),
        );
    }
    if summary.interest_gross > HALF_CENT {
        push(
            "2TR",
            "2042",
            "Intérêts et autres produits de placement à revenu fixe",
            "Intérêts des espèces, avant impôt",
            Some(summary.interest_gross),
        );
    }
    if income {
        for (case, label) in [
            ("2AB", "Crédits d'impôt sur valeurs étrangères"),
            ("2CK", "Prélèvement forfaitaire non libératoire déjà versé"),
            (
                "2BH",
                "Revenus déjà soumis aux prélèvements sociaux avec CSG déductible si option barème",
            ),
        ] {
            push(case, "2042", label, "À reprendre de l'IFU", None);
        }
    }
    let gain = summary.cto_net - summary.carry_used;
    if summary.cto_net > HALF_CENT && gain > HALF_CENT {
        push(
            "3VG",
            "2042-C",
            "Gains de cession de valeurs mobilières : plus-value avant abattement",
            "Résultat des ventes du CTO, moins les moins-values antérieures imputées",
            Some(gain),
        );
    }
    if summary.cto_net < -HALF_CENT {
        push(
            "3VH",
            "2042-C",
            "Moins-value de l'année",
            "Perte nette des ventes de l'année seule",
            Some(-summary.cto_net),
        );
    }
    // Nothing when the disposals are exempt.
    if summary.crypto_net > HALF_CENT {
        push(
            "3AN",
            "2042-C",
            "Cession d'actifs numériques, report de la 2086 : plus-value",
            "Résultat des cessions de crypto de l'année",
            Some(summary.crypto_net),
        );
    }
    if summary.crypto_net < -HALF_CENT {
        push(
            "3BN",
            "2042-C",
            "Cession d'actifs numériques, report de la 2086 : moins-value",
            "Résultat des cessions de crypto de l'année",
            Some(-summary.crypto_net),
        );
    }
    boxes
}

fn form_2086(sales: &[CryptoSale], exempt: bool) -> Option<Form2086> {
    if sales.is_empty() {
        return None;
    }
    let line = |number, label, value: &dyn Fn(&CryptoSale) -> f64| FormLine {
        number,
        label,
        values: sales.iter().map(value).collect(),
    };
    // Trade Republic only sells against euros: no balancing payment (lines 216 and 222).
    let mut lines = vec![
        line(
            "212",
            "Valeur globale du portefeuille au moment de la cession",
            &|sale| sale.portfolio_value,
        ),
        line("213", "Prix de cession", &|sale| sale.proceeds + sale.fee),
        line("214", "Frais de cession", &|sale| sale.fee),
        line("215", "Prix de cession net des frais", &|sale| {
            sale.proceeds
        }),
        line("216", "Soulte reçue ou versée lors de la cession", &|_| 0.0),
        line("217", "Prix de cession net des soultes", &|sale| {
            sale.proceeds + sale.fee
        }),
        line("218", "Prix de cession net des frais et soultes", &|sale| {
            sale.proceeds
        }),
    ];
    let proceeds: f64 = sales.iter().map(|sale| sale.proceeds).sum();
    let gain: f64 = sales.iter().map(|sale| sale.gain).sum();
    let mut totals = vec![Total {
        number: "51",
        label: "Total des prix de cession au niveau du foyer fiscal",
        amount: proceeds,
    }];
    // An exempt year only needs the prices.
    if !exempt {
        lines.extend([
            line("220", "Prix total d'acquisition", &|sale| {
                sale.acquisition_before + sale.charged_before
            }),
            line(
                "221",
                "Fractions de capital initial contenues dans le prix total d'acquisition",
                &|sale| sale.charged_before,
            ),
            line(
                "222",
                "Soultes reçues en cas d'échanges antérieurs",
                &|_| 0.0,
            ),
            line("223", "Prix total d'acquisition net", &|sale| {
                sale.acquisition_before
            }),
            line(
                "",
                "Plus-values et moins-values : l. 218 − [l. 223 × (l. 217 / l. 212)]",
                &|sale| sale.gain,
            ),
        ]);
        totals.insert(
            0,
            Total {
                number: "224",
                label: "Plus-value ou moins-value globale du déclarant 1",
                amount: gain,
            },
        );
        totals.push(Total {
            number: "52",
            label: "Total des plus-values et moins-values du foyer, à reporter en 3AN ou 3BN",
            amount: gain,
        });
    }
    Some(Form2086 {
        sales: sales
            .iter()
            .map(|sale| Disposal {
                day: sale.day,
                name: sale.name.clone(),
            })
            .collect(),
        date_label: "Date de la cession",
        lines,
        totals,
        note: exempt.then_some(EXEMPT),
    })
}

/// Only when losses of earlier years are set off this year.
fn form_2074(tax: &TaxYear, year: i32) -> Option<Form2074> {
    let used = tax.summary.carry_used;
    if used <= HALF_CENT {
        return None;
    }
    let mut lines = Vec::new();
    let before = format!(
        "Montant de vos moins-values antérieures reportables sur 10 ans : situation au 31.12.{}",
        year - 1
    );
    for loss in &tax.carry {
        let left = loss.left + loss.used_in_year;
        if loss.year < year && loss.usable_until >= year && left > HALF_CENT {
            lines.push(CarryLine {
                number: "Cadre 10",
                label: before.clone(),
                year: Some(loss.year),
                amount: left,
            });
        }
    }
    lines.push(CarryLine {
        number: "1164",
        label: "Total des moins-values antérieures imputées".to_owned(),
        year: None,
        amount: used,
    });
    let after =
        format!("Suivi de vos moins-values antérieures reportables : situation au 31.12.{year}");
    for loss in &tax.carry {
        // A loss of ten years ago cannot be carried any further.
        if loss.usable_until > year && loss.left > HALF_CENT {
            lines.push(CarryLine {
                number: "Cadre 12",
                label: after.clone(),
                year: Some(loss.year),
                amount: loss.left,
            });
        }
    }
    Some(Form2074 { lines, note: CMV })
}

/// `tax` is the estimate of `year`, which must be over.
impl Declaration {
    /// Says whose documents to compare with.
    pub fn of_broker(mut self, broker: &str) -> Self {
        self.intro = self.intro.replace(TRADE_REPUBLIC, broker);
        broker.clone_into(&mut self.broker);
        self
    }
}

pub fn declare(tax: &TaxYear, year: i32) -> Declaration {
    let withheld: f64 = tax
        .income
        .iter()
        .filter(|line| line.label == DIVIDENDS_CTO || line.label == INTERESTS)
        .map(|line| line.withheld)
        .sum();
    Declaration {
        year,
        intro: INTRO.to_owned(),
        broker: TRADE_REPUBLIC.to_owned(),
        other_year: (year != FORMS_YEAR).then_some(OTHER_YEAR),
        boxes: boxes(tax),
        withheld: (withheld > HALF_CENT).then_some(withheld),
        form2086: form_2086(&tax.crypto_sales, tax.summary.crypto_exempt),
        form2074: form_2074(tax, year),
        reminder: REMINDER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::classify::Flow;
    use crate::domain::classify::Kind;
    use crate::domain::tax::tests::{at, crypto_closes, crypto_ops, day, near, op};
    use crate::domain::tax::{estimate, Account, Inputs, Op, PeaInput, Rates};

    /// The fictitious year of the tests of `tax.rs`, in 2026: its two sales of crypto-assets,
    /// its sale of the CTO, a loss of 2025, a dividend of each account and an interest.
    fn operations() -> Vec<Op> {
        let cto = |isin, kind, ts, shares, amount| op(Account::Cto, isin, kind, ts, shares, amount);
        let mut dividend = cto("FR1", Kind::Dividend, at(2026, 5, 2), 15.0, 6.43);
        dividend.tax = 3.77;
        let pea = op(
            Account::Pea,
            "FR2",
            Kind::Dividend,
            at(2026, 6, 2),
            1.0,
            20.0,
        );
        let mut interest = cto("", Kind::Ignore, at(2026, 9, 1), 0.0, 0.50);
        interest.isin = None;
        interest.flow = Flow::Interest;
        interest.tax = 0.15;
        let mut ops = vec![
            cto("FR9", Kind::Buy, at(2025, 1, 5), 1.0, 300.0),
            cto("FR9", Kind::Sell, at(2025, 2, 5), 1.0, 200.0),
            cto("FR1", Kind::Buy, at(2026, 1, 5), 10.0, 1001.0),
            cto("FR1", Kind::Buy, at(2026, 2, 5), 10.0, 1201.0),
            cto("FR1", Kind::Sell, at(2026, 3, 5), 5.0, 700.0),
            dividend,
            pea,
            interest,
        ];
        ops.extend(crypto_ops());
        ops.sort_by_key(|op| op.ts);
        ops
    }

    fn declared(ops: &[Op], year: i32) -> Declaration {
        let closes = crypto_closes();
        let tax = estimate(
            ops,
            &Inputs {
                year,
                today: day(2027, 2, 1),
                rates: Rates::default_for(year),
                pea: PeaInput {
                    open_date: None,
                    prior_deposits: 0.0,
                    value: 0.0,
                },
                held: &[],
                closes: &closes,
            },
        );
        declare(&tax, year)
    }

    fn amounts(declaration: &Declaration) -> Vec<(&'static str, Option<i64>)> {
        declaration
            .boxes
            .iter()
            .map(|line| {
                let cents = line.amount.map(|value| (value * 100.0).round() as i64);
                (line.case, cents)
            })
            .collect()
    }

    #[test]
    fn fills_the_boxes_of_a_year() {
        let found = declared(&operations(), 2026);
        assert_eq!(
            amounts(&found),
            [
                ("2DC", Some(1020)),
                ("2TR", Some(50)),
                ("2AB", None),
                ("2CK", None),
                ("2BH", None),
                // 149.50 of gains, less the loss of 100 of 2025.
                ("3VG", Some(4950)),
                // 150 and 240 of the two disposals.
                ("3AN", Some(39000)),
            ]
        );
        // The PEA is left out of what was withheld.
        assert!(near(found.withheld.unwrap(), 3.92));
        assert!(found.other_year.is_some());
    }

    #[test]
    fn lays_out_the_disposals_as_form_2086() {
        let form = declared(&operations(), 2026).form2086.unwrap();
        assert_eq!(form.sales.len(), 2);
        assert_eq!(form.sales[0].day, day(2026, 3, 1));
        let numbers: Vec<&str> = form.lines.iter().map(|line| line.number).collect();
        assert_eq!(
            numbers,
            ["212", "213", "214", "215", "216", "217", "218", "220", "221", "222", "223", ""]
        );
        let second = |number: &str| {
            form.lines
                .iter()
                .find(|line| line.number == number)
                .unwrap()
                .values[1]
        };
        assert!(near(second("212"), 2000.0));
        assert!(near(second("213"), 800.0) && near(second("218"), 800.0));
        // 2000 paid in all, of which 600 charged to the first disposal.
        assert!(near(second("220"), 2000.0) && near(second("221"), 600.0));
        assert!(near(second("223"), 1400.0));
        assert!(near(second(""), 240.0));
        let totals: Vec<(&str, f64)> = form
            .totals
            .iter()
            .map(|total| (total.number, total.amount))
            .collect();
        assert_eq!(totals.len(), 3);
        assert!(totals[0].0 == "224" && near(totals[0].1, 390.0));
        assert!(totals[1].0 == "51" && near(totals[1].1, 1550.0));
        assert!(totals[2].0 == "52" && near(totals[2].1, 390.0));
        assert!(form.note.is_none());
    }

    #[test]
    fn follows_the_fees_through_the_lines() {
        let mut ops = operations();
        let sale = ops
            .iter_mut()
            .find(|op| op.account == Account::Crypto && op.kind == Kind::Sell)
            .unwrap();
        sale.amount = 749.0;
        sale.fee = 1.0;
        let form = declared(&ops, 2026).form2086.unwrap();
        let first: Vec<f64> = form.lines.iter().map(|line| line.values[0]).collect();
        assert!(near(first[1], 750.0) && near(first[2], 1.0) && near(first[3], 749.0));
        // 218 − 223 × (217 / 212).
        assert!(near(first[11], first[6] - first[10] * first[5] / first[0]));
        assert!(near(first[11], 149.0));
    }

    #[test]
    fn shows_form_2074_only_when_earlier_losses_are_used() {
        let found = declared(&operations(), 2026).form2074.unwrap();
        let lines: Vec<(&str, Option<i32>, f64)> = found
            .lines
            .iter()
            .map(|line| (line.number, line.year, line.amount))
            .collect();
        // The loss of 2025 is used up: nothing in frame 12.
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].0, lines[0].1), ("Cadre 10", Some(2025)));
        assert!(near(lines[0].2, 100.0) && near(lines[1].2, 100.0));
        assert!(found.lines[0].label.ends_with("31.12.2025"));

        // A gain smaller than the loss: part of it stays, and there is no 3VG.
        let mut ops = operations();
        let sale = ops
            .iter_mut()
            .find(|op| op.isin.as_deref() == Some("FR1") && op.kind == Kind::Sell)
            .unwrap();
        sale.amount = 590.5;
        let found = declared(&ops, 2026);
        assert!(found.boxes.iter().all(|line| line.case != "3VG"));
        let lines = found.form2074.unwrap().lines;
        let last = lines.last().unwrap();
        assert_eq!((last.number, last.year), ("Cadre 12", Some(2025)));
        assert!(near(last.amount, 60.0));
    }

    #[test]
    fn a_year_with_a_loss_alone_fills_3vh() {
        let found = declared(&operations(), 2025);
        assert_eq!(amounts(&found), [("3VH", Some(10000))]);
        assert!(found.form2074.is_none() && found.form2086.is_none());
        assert!(found.withheld.is_none() && found.other_year.is_none());
    }

    #[test]
    fn crypto_losses_and_exempt_years() {
        let crypto = |kind, month, shares, amount| {
            op(
                Account::Crypto,
                "BTC",
                kind,
                at(2025, month, 1),
                shares,
                amount,
            )
        };
        // Bought 1000, half sold 400: 400 − 1000 × 400 / 800.
        let loss = declared(
            &[
                crypto(Kind::Buy, 1, 1.0, 1000.0),
                crypto(Kind::Sell, 2, 0.5, 400.0),
            ],
            2025,
        );
        assert_eq!(amounts(&loss), [("3BN", Some(10000))]);
        let exempt = declared(
            &[
                crypto(Kind::Buy, 1, 1.0, 100.0),
                crypto(Kind::Sell, 2, 0.5, 80.0),
            ],
            2025,
        );
        assert!(exempt.boxes.is_empty());
        let form = exempt.form2086.unwrap();
        assert_eq!(form.lines.last().unwrap().number, "218");
        assert_eq!(form.totals.len(), 1);
        assert!(form.totals[0].number == "51" && near(form.totals[0].amount, 80.0));
        assert!(form.note.is_some());
    }
}
