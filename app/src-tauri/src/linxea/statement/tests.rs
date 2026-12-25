use super::*;

pub fn sample(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/linxea-samples")
        .join(name);
    std::fs::read(path).unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn read_sample(name: &str) -> Result<Vec<Read>, AppError> {
    read(&sample(name), day("2026-12-25"))
}

fn refusal(name: &str) -> String {
    match read_sample(name) {
        Err(AppError::Invalid(message)) => message,
        other => panic!("{name} not refused: {other:?}"),
    }
}

#[test]
fn reads_a_single_fund() {
    let contracts = read_sample("un-support.xlsx").unwrap();
    assert_eq!(contracts.len(), 1);
    let contract = &contracts[0];
    assert_eq!(contract.number, "10000002");
    assert_eq!(contract.product, "Linxea Spirit 2");
    assert_eq!(contract.statement.day, day("2026-12-18"));
    assert_eq!(
        contract.statement.lines,
        [Line {
            name: "iShares Core MSCI World".into(),
            isin: Some("IE00B4L5Y983".into()),
            kind: Kind::Fund,
            units: Some(Units {
                count: 62.41837,
                price: 109.85,
                day: day("2026-12-18"),
            }),
            amount: 6856.66,
            cost: Some(96.2),
        }]
    );
}

#[test]
fn reads_what_has_no_isin_or_no_units() {
    let contracts = read_sample("complet.xlsx").unwrap();
    // Dated from its latest price: the others are older.
    assert_eq!(contracts[0].statement.day, day("2026-12-18"));
    let lines = &contracts[0].statement.lines;
    let kinds: Vec<Kind> = lines.iter().map(|line| line.kind).collect();
    assert_eq!(
        kinds,
        [Kind::Fund, Kind::Fund, Kind::RealEstate, Kind::Euro]
    );
    assert_eq!(lines[2].isin, None);
    assert_eq!(lines[2].units.unwrap().day, day("2026-09-30"));
    assert_eq!(
        (lines[3].units, lines[3].amount, lines[3].cost),
        (None, 6214.3, None)
    );
    // Found by name, wherever the columns are.
    assert_eq!(read_sample("autre-ordre.xlsx").unwrap(), contracts);
}

#[test]
fn keeps_two_lines_of_a_fund_and_two_contracts_apart() {
    let lines = read_sample("deux-lignes.xlsx").unwrap()[0]
        .statement
        .lines
        .clone();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].isin, lines[1].isin);

    let contracts = read_sample("deux-contrats.xlsx").unwrap();
    assert_eq!(contracts.len(), 2);
    assert_eq!(contracts[1].number, "20000003");
    assert_eq!(contracts[1].statement.day, day("2026-12-16"));
    assert_eq!(contracts[1].statement.lines.len(), 1);
}

#[test]
fn refuses_the_whole_file_and_says_why() {
    for (name, expected) in [
        ("colonne-absente.xlsx", "« ISIN »"),
        ("montant-faux.xlsx", "Ligne 3"),
        (
            "parts-illisibles.xlsx",
            "La ligne 2 est illisible (« Nbre de parts »)",
        ),
        ("date-illisible.xlsx", "La ligne 2 est illisible (« Date »)"),
        ("sans-date.xlsx", "aucune date"),
        ("vide.xlsx", "aucun support"),
        ("etranger.xlsx", "n'est pas un export Excel de Linxea"),
    ] {
        let message = refusal(name);
        assert!(message.contains(expected), "{name}: {message}");
    }
    let xtb =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/xtb-samples/complet.xlsx");
    let xtb = read(&std::fs::read(xtb).unwrap(), day("2026-12-25"));
    assert!(matches!(xtb, Err(AppError::Invalid(message)) if message.contains("de Linxea")));
    // A price of tomorrow.
    assert!(read(&sample("un-support.xlsx"), day("2026-12-17")).is_err());
}

/// The real export stays out of the repository: `VIGIE_LINXEA_REEL=<file> cargo test --lib
/// linxea -- --ignored`. Says nothing of what it holds.
#[test]
#[ignore = "needs a real export"]
fn reads_a_real_export() {
    let path = std::env::var("VIGIE_LINXEA_REEL").unwrap();
    let contracts = read(&std::fs::read(path).unwrap(), crate::commands::today()).unwrap();
    assert!(contracts
        .iter()
        .all(|contract| !contract.statement.lines.is_empty()));
}
