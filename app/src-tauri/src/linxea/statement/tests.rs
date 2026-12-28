use super::*;

fn sample(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/linxea-samples")
        .join(name);
    std::fs::read(path).unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn read_sample(name: &str) -> Result<Read, AppError> {
    read(&sample(name), day("2026-12-25"))
}

fn refusal(name: &str) -> String {
    match read_sample(name) {
        Err(AppError::Invalid(message)) => message,
        other => panic!("{name} not refused: {other:?}"),
    }
}

#[test]
fn reads_the_contract_its_situation_and_every_operation() {
    let read = read_sample("releve.pdf").unwrap();
    assert_eq!(read.number, "10000002");
    assert_eq!(read.product, "Linxea Spirit 2");
    assert_eq!(read.opened_on, day("2026-03-03"));
    // Dated from its price, not from the day it was asked for.
    assert_eq!(read.statement.day, day("2026-12-24"));
    // The name is written on two lines, around that of the figures.
    assert_eq!(
        read.statement.lines,
        [Line {
            name: "iShares Core MSCI World".into(),
            isin: Some("IE00B4L5Y983".into()),
            kind: Kind::Fund,
            units: Some(Units {
                count: 14.12239,
                price: 110.8,
                day: day("2026-12-24"),
            }),
            amount: 1564.76,
            cost: Some(98.07),
        }]
    );
    let kinds: Vec<OpKind> = read.operations.iter().map(|one| one.kind).collect();
    use OpKind::{Deposit, Fee, Switch};
    assert_eq!(
        kinds,
        [Deposit, Switch, Switch, Deposit, Fee, Deposit, Fee, Fee]
    );
    let switch = &read.operations[1];
    assert_eq!(switch.label, "Arbitrage de fin de délai de renonciation");
    assert_eq!((switch.day, switch.gross), (day("2026-04-02"), 1000.0));
    assert_eq!(switch.movements.len(), 3);
    assert_eq!(
        (switch.movements[0].amount, switch.movements[0].units),
        (-1000.0, None)
    );
    assert_eq!(
        switch.movements[2],
        Movement {
            name: "iShares Core MSCI EM IMI".into(),
            isin: Some("IE00BKM4GZ66".into()),
            amount: 400.0,
            price: Some(32.0),
            units: Some(12.5),
            day: day("2026-04-02"),
        }
    );
}

#[test]
fn reads_a_fund_in_euros_with_its_interest() {
    let read = read_sample("autre-contrat.pdf").unwrap();
    assert_eq!(read.number, "20000003");
    let line = &read.statement.lines[0];
    assert_eq!(
        (line.kind, line.units, line.amount),
        (Kind::Euro, None, 512.3)
    );
    // No price gives a day: that of the statement.
    assert_eq!(read.statement.day, day("2026-12-24"));
}

#[test]
fn refuses_the_whole_file_and_says_why() {
    for (name, expected) in [
        ("rachat.pdf", "« Rachat partiel », du 18/12/2026"),
        ("parts-fausses.pdf", "ne redonnent pas les parts"),
        ("montant-faux.pdf", "ne donnent pas un montant"),
        ("arbitrage-faux.pdf", "ne tombent pas juste"),
        ("total-faux.pdf", "ne donnent pas la valeur atteinte"),
        ("sans-operation.pdf", "ne liste aucune opération"),
        ("etranger.pdf", "n'est pas un « Relevé de Situation »"),
    ] {
        let message = refusal(name);
        assert!(message.contains(expected), "{name}: {message}");
    }
    for bytes in [&b"not a pdf"[..], &sample("releve.pdf")[..200]] {
        assert!(matches!(
            read(bytes, day("2026-12-25")),
            Err(AppError::Invalid(message)) if message.contains("n'a pas pu être lu")
        ));
    }
    // A price of tomorrow.
    assert!(read(&sample("releve.pdf"), day("2026-12-23")).is_err());
}

/// The real statement stays out of the repository: `VIGIE_LINXEA_REEL=<file> cargo test --lib
/// linxea -- --ignored --nocapture`. Says only counts and whether the value adds up.
#[test]
#[ignore = "needs a real statement"]
fn reads_a_real_statement() {
    let path = std::env::var("VIGIE_LINXEA_REEL").unwrap();
    let read = read(&std::fs::read(path).unwrap(), crate::commands::today()).unwrap();
    assert!(!read.statement.lines.is_empty());
    let paid = crate::domain::insurance::paid(&read.operations);
    println!(
        "{} opérations, {} supports, versé {paid:.2}, valeur {:.2}, frais {:?}",
        read.operations.len(),
        read.statement.lines.len(),
        read.statement.total(),
        crate::domain::insurance::fees(&read.operations)
    );
}
