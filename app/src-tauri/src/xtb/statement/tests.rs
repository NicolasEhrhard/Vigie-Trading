use std::collections::BTreeMap;

use super::*;

fn sample(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/xtb-samples")
        .join(name);
    std::fs::read(path).unwrap()
}

fn refusal(bytes: &[u8]) -> String {
    match read(bytes) {
        Err(AppError::Invalid(message)) => message,
        other => panic!("not refused: {other:?}"),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// What the purchases and the sales leave, by symbol.
fn left(operations: &[BrokerOperation]) -> BTreeMap<String, f64> {
    let mut left = BTreeMap::new();
    for operation in operations {
        let sign = match operation.kind {
            Kind::Buy => 1.0,
            Kind::Sell => -1.0,
            _ => continue,
        };
        let code = operation.instrument.as_ref().unwrap().code.clone();
        *left.entry(code).or_insert(0.0) += sign * operation.quantity.unwrap();
    }
    left.retain(|_, quantity: &mut f64| quantity.abs() > 1e-9);
    left
}

fn held(statement: &Statement) -> BTreeMap<String, f64> {
    let line = |p: &BrokerPosition| (p.instrument.code.clone(), p.quantity);
    statement.positions.iter().map(line).collect()
}

#[test]
fn reads_a_whole_export() {
    let statement = read(&sample("complet.xlsx")).unwrap();
    assert_eq!(statement.account, "10000001");
    assert_eq!(statement.currency.as_deref(), Some("EUR"));
    // 1 January 2006, 10 July 2025 at 20:00:00 and one second later.
    assert_eq!(statement.from, 1_136_073_600);
    assert_eq!(statement.to, 1_752_177_600);
    assert_eq!(statement.positions_at, 1_752_177_601);
    let read = &statement.operations;
    assert!(read.unknown_types.is_empty() && read.problems.is_empty());
    // 17 lines: 3 of CFD aside, and the tax joined to its dividend.
    assert_eq!(read.operations.len(), 13);
    assert_eq!(statement.set_aside.lines, 3);
    assert!(near(statement.set_aside.result, -9.55));
    // The ETF also traded as a CFD is sold: only what is owned is left.
    let expected = BTreeMap::from([("AIR.FR".to_owned(), 2.0), ("MSFT.US".to_owned(), 6.0)]);
    assert_eq!(held(&statement), expected);
    assert_eq!(left(&read.operations), expected);
    assert_eq!(statement.positions[0].instrument.name, "Microsoft");
    assert_eq!(statement.positions[0].instrument.nature, Nature::Stock);
}

#[test]
fn translates_each_type_of_line() {
    let statement = read(&sample("complet.xlsx")).unwrap();
    let find = |id: &str| {
        let id = format!("xtb:10000001:{id}");
        let mut all = statement.operations.operations.iter();
        all.find(|operation| operation.id == id).unwrap()
    };
    let buy = find("900000002");
    assert_eq!((buy.kind, buy.flow), (Kind::Buy, Flow::None));
    // 20 January 2025 at 15:00 UTC. The price is in euros, not the 400 dollars of the comment.
    assert_eq!(buy.ts, 1_737_385_200);
    assert!(near(buy.amount, 3600.0) && near(buy.price.unwrap(), 360.0));
    let sale = find("900000012");
    assert_eq!((sale.kind, sale.quantity), (Kind::Sell, Some(4.0)));
    assert!(near(sale.amount, 1520.0) && near(sale.price.unwrap(), 380.0));
    assert_eq!(find("900000003").quantity, Some(5.5));
    let dividend = find("900000013");
    assert_eq!(dividend.kind, Kind::Dividend);
    assert!(near(dividend.amount, 6.46) && near(dividend.tax, 1.14));
    assert!(dividend.raw.contains("900000014"));
    // Fees and taxes debited later: lines of their own, that change no position.
    for (id, fee) in [("900000015", 0.01), ("900000005", 1.2)] {
        let line = find(id);
        assert_eq!((line.kind, line.flow), (Kind::Ignore, Flow::Other));
        assert!(near(line.fee, fee) && line.quantity.is_none());
        assert!(line.instrument.is_some());
    }
    for (id, flow) in [
        ("900000001", Flow::Deposit),
        ("900000017", Flow::Withdrawal),
        ("900000007", Flow::Withdrawal),
        ("900000008", Flow::Deposit),
        ("900000016", Flow::Interest),
    ] {
        assert_eq!((find(id).kind, find(id).flow), (Kind::Ignore, flow), "{id}");
        assert!(find(id).amount > 0.0);
    }
    let times: Vec<i64> = statement
        .operations
        .operations
        .iter()
        .map(|o| o.ts)
        .collect();
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]));
}

#[test]
fn the_same_operation_keeps_its_identifier_and_content_from_one_export_to_the_next() {
    let whole = read(&sample("complet.xlsx")).unwrap().operations.operations;
    let start = read(&sample("debut.xlsx")).unwrap();
    assert_eq!(start.operations.operations.len(), 3);
    for operation in &start.operations.operations {
        assert!(whole.contains(operation), "{}", operation.id);
    }
    assert_eq!(held(&start), left(&start.operations.operations));
}

#[test]
fn an_unknown_type_is_kept_and_told() {
    let read = read(&sample("type-inconnu.xlsx")).unwrap().operations;
    assert_eq!(read.operations.len(), 13);
    assert!(read.unknown_types.contains("Mystery bonus") && read.unknown_types.len() == 1);
}

#[test]
fn a_gap_with_the_positions_can_be_seen() {
    let statement = read(&sample("ecart-positions.xlsx")).unwrap();
    assert_ne!(held(&statement), left(&statement.operations.operations));
}

#[test]
fn an_empty_history_is_read() {
    let statement = read(&sample("vide.xlsx")).unwrap();
    assert!(statement.operations.operations.is_empty() && statement.positions.is_empty());
}

#[test]
fn refuses_what_it_does_not_understand() {
    let line = refusal(&sample("ligne-illisible.xlsx"));
    assert!(line.contains("La ligne 19 "), "{line}");
    let column = refusal(&sample("colonne-absente.xlsx"));
    assert!(
        column.contains("Cash Operations") && column.contains("« ID »"),
        "{column}"
    );
    assert!(refusal(&sample("en-dollars.xlsx")).contains("en USD"));
    let foreign = "Ce fichier n'est pas un export Excel de XTB.";
    assert_eq!(refusal(&sample("etranger.xlsx")), foreign);
    assert_eq!(refusal(b"%PDF-1.7 not a workbook"), foreign);
    assert_eq!(refusal(b""), foreign);
    let whole = sample("complet.xlsx");
    refusal(&whole[..whole.len() / 2]);
    assert!(refusal(&vec![0; 21 * 1024 * 1024]).contains("trop gros"));
    // The total of XTB does not match its lines.
    let total = refusal(&sample("total-faux.xlsx"));
    assert!(total.contains("total"), "{total}");
}

#[test]
fn reads_the_quantity_in_the_comment() {
    assert_eq!(traded("OPEN BUY 5.5 @ 100", "OPEN"), Some(5.5));
    assert_eq!(traded("OPEN BUY AIR.FR 2 @ 150", "OPEN"), Some(2.0));
    assert_eq!(traded("CLOSE BUY 4/10 @ 422.2222", "CLOSE"), Some(4.0));
    for refused in [
        "OPEN BUY deux titres",
        "OPEN SELL 2 @ 150",
        "OPEN BUY 2/4 @ 150",
        "OPEN BUY 0 @ 150",
        "OPEN BUY -2 @ 150",
        "OPEN BUY 1e3 @ 150",
        "OPEN BUY inf @ 150",
        "OPEN BUY 1,5 @ 150",
        "OPEN BUY 2",
        "",
    ] {
        assert_eq!(traded(refused, "OPEN"), None, "{refused}");
    }
    assert_eq!(traded("CLOSE BUY 11/10 @ 4", "CLOSE"), None);
    assert_eq!(traded("OPEN BUY 2 @ 150", "CLOSE"), None);
}

/// On a real export, kept out of the repository. It prints counts only:
/// `VIGIE_XTB_EXPORT=<file> cargo test real_export -- --ignored --nocapture`.
#[test]
#[ignore = "needs a real export"]
fn a_real_export_agrees_with_itself() {
    let bytes = std::fs::read(std::env::var("VIGIE_XTB_EXPORT").unwrap()).unwrap();
    let start = std::time::Instant::now();
    let statement = read(&bytes).unwrap();
    println!("read in {:?}", start.elapsed());
    let read = &statement.operations;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for operation in &read.operations {
        *counts
            .entry(format!("{:?}/{:?}", operation.kind, operation.flow))
            .or_default() += 1;
    }
    println!("{counts:?}, {} CFD lines aside", statement.set_aside.lines);
    println!("{:?} {} problems", read.unknown_types, read.problems.len());
    assert_eq!(held(&statement), left(&read.operations));
    assert!(read.unknown_types.is_empty() && read.problems.is_empty());
}
