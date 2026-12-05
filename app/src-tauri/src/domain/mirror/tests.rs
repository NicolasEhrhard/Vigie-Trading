//! Invented operations where every main figure is worked out by hand.

use chrono::Days;

use super::*;

fn day(year: i32, month: u32, number: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, number).unwrap()
}

fn later(date: NaiveDate, days: u64) -> NaiveDate {
    date.checked_add_days(Days::new(days)).unwrap()
}

fn today() -> NaiveDate {
    day(2026, 12, 4)
}

fn noon(date: NaiveDate) -> i64 {
    end_of_day(date) - 43_200
}

fn operation(date: NaiveDate, kind: Kind, shares: f64, amount: f64) -> Movement {
    Movement {
        ts: noon(date),
        kind,
        shares,
        amount,
    }
}

fn buy(date: NaiveDate, shares: f64, amount: f64) -> Movement {
    operation(date, Kind::Buy, shares, amount)
}

fn sell(date: NaiveDate, shares: f64, amount: f64) -> Movement {
    operation(date, Kind::Sell, shares, amount)
}

fn line(name: &str, movements: Vec<Movement>, closes: &[(NaiveDate, f64)]) -> Line {
    Line {
        account: "CTO".to_owned(),
        isin: format!("ISIN-{name}"),
        name: name.to_owned(),
        holding: Holding {
            movements,
            closes: closes.iter().copied().collect(),
            spread: 0.0,
        },
        ..Line::default()
    }
}

fn measured(lines: &[Line]) -> Mirror {
    measure(Input {
        lines,
        charges: &[],
        today: today(),
        value_now: 0.0,
    })
}

fn near(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|value| (value - expected).abs() < 1e-9)
}

/// Five days of sale: « Alpha » is sold in gain each time, « Delta » once in loss;
/// « Beta » stays in loss and « Gamma » in gain.
fn sellers() -> Vec<Line> {
    let bought = day(2026, 1, 5);
    let first = day(2026, 2, 2);
    let days: Vec<NaiveDate> = (0..5).map(|ahead| later(first, ahead)).collect();
    let alpha = std::iter::once(buy(bought, 10.0, 1000.0))
        .chain(days.iter().map(|date| sell(*date, 1.0, 120.0)))
        .collect();
    let mut lost = line("Epsilon", vec![buy(bought, 1.0, 100.0)], &[(first, 50.0)]);
    // Held in another account: it counts for nothing in the sales of this one.
    lost.account = "PEA".to_owned();
    vec![
        line("Alpha", alpha, &[(first, 120.0)]),
        line("Beta", vec![buy(bought, 1.0, 100.0)], &[(first, 90.0)]),
        line("Gamma", vec![buy(bought, 1.0, 100.0)], &[(first, 110.0)]),
        line(
            "Delta",
            vec![buy(bought, 2.0, 200.0), sell(first, 1.0, 80.0)],
            &[(first, 80.0)],
        ),
        lost,
    ]
}

#[test]
fn compares_the_shares_of_the_lines_sold_in_gain_and_in_loss() {
    let found = measured(&sellers()).disposition;
    assert_eq!((found.realised_gains, found.paper_gains), (5, 5));
    // « Beta » five days, « Delta » the four days after its sale.
    assert_eq!((found.realised_losses, found.paper_losses), (1, 9));
    assert!(near(found.gains_pct, 50.0) && near(found.losses_pct, 10.0));
    assert!(found.enough);
    assert_eq!(found.skipped_days, 0);
}

#[test]
fn leaves_out_the_days_without_a_close_of_a_line_kept() {
    let mut lines = sellers();
    // The closes of « Beta » only start on the third day of sale: two weeks before it
    // there is nothing to judge it with.
    lines[1].holding.closes = BTreeMap::from([(day(2026, 2, 4), 90.0)]);
    let found = measured(&lines).disposition;
    assert_eq!(found.skipped_days, 2);
    assert_eq!((found.realised_gains, found.realised_losses), (3, 0));
    assert!(!found.enough);
}

/// Five sales at 100 a share; three months later the price is the one given.
fn sold_then(prices: [f64; 5]) -> Vec<Line> {
    let sold = day(2026, 3, 2);
    prices
        .iter()
        .enumerate()
        .map(|(index, price)| {
            line(
                &format!("Titre {index}"),
                vec![buy(day(2026, 1, 5), 2.0, 150.0), sell(sold, 2.0, 200.0)],
                &[(day(2026, 6, 2), *price)],
            )
        })
        .collect()
}

#[test]
fn takes_the_median_of_the_change_three_months_after_the_sales() {
    let found = measured(&sold_then([90.0, 95.0, 104.0, 110.0, 120.0])).after_sales;
    assert!(found.enough);
    assert!(near(found.median_pct, 4.0), "{found:?}");
    let row = found.rows.iter().find(|row| row.name == "Titre 2").unwrap();
    assert!(near(Some(row.price), 100.0));
    assert!(near(row.changes[1], 4.0));
    // Two shares kept would be worth 208 for 200 received.
    assert!(near(row.kept, 8.0));
    // No close then, and a year later is still to come.
    assert_eq!((row.changes[0], row.changes[3]), (None, None));
    let four = measured(&sold_then([90.0, 95.0, 104.0, 110.0, 120.0])[..4]).after_sales;
    assert!(!four.enough);
}

/// A line bought once, after 21 closes going from 100 to `last`.
fn bought_after(name: &str, last: f64) -> Line {
    let first = day(2026, 4, 1);
    let mut closes: Vec<(NaiveDate, f64)> =
        (0..20).map(|ahead| (later(first, ahead), 100.0)).collect();
    closes.push((later(first, 20), last));
    let mut found = line(name, vec![buy(later(first, 21), 1.0, last)], &[]);
    found.candles = closes.into_iter().collect();
    found
}

#[test]
fn counts_the_purchases_made_after_a_rise() {
    let mut lines: Vec<Line> = [115.0, 111.0, 110.0, 97.0, 102.0]
        .into_iter()
        .enumerate()
        .map(|(index, last)| bought_after(&format!("Titre {index}"), last))
        .collect();
    // Shares received without a payment are not a purchase.
    let mut gift = bought_after("Cadeau", 200.0);
    gift.gifts = vec![gift.holding.movements[0].ts];
    lines.push(gift);
    // Twenty closes are not enough to look twenty days back.
    let mut short = bought_after("Court", 200.0);
    short.candles.pop_first();
    lines.push(short);
    let found = measured(&lines).after_rise;
    assert!(found.enough);
    assert_eq!(found.purchases, 5);
    // +15 % and +11 %: exactly +10 % is not more than 10 %.
    assert!(near(found.share_pct, 40.0), "{found:?}");
    let count = |from: i32| {
        found
            .bins
            .iter()
            .find(|bin| bin.from == Some(from))
            .map(|bin| bin.count)
    };
    assert_eq!(
        (count(15), count(10), count(-5), count(0)),
        (Some(1), Some(2), Some(1), Some(1))
    );
    assert_eq!(found.bins.iter().map(|bin| bin.count).sum::<usize>(), 5);
    assert_eq!(
        (bin_of(-80.0), bin_of(-30.0), bin_of(30.0), bin_of(400.0)),
        (0, 1, 13, 13)
    );
}

#[test]
fn tells_the_reinforcements_under_and_over_the_cost() {
    let first = day(2026, 1, 5);
    let found = measured(&[line(
        "Alpha",
        vec![
            buy(first, 10.0, 1000.0),
            // The same day as the first purchase: not a reinforcement.
            buy(first, 10.0, 800.0),
            buy(day(2026, 2, 2), 1.0, 80.0),
            buy(day(2026, 3, 2), 1.0, 70.0),
            buy(day(2026, 4, 1), 1.0, 60.0),
            buy(day(2026, 5, 4), 1.0, 150.0),
            buy(day(2026, 6, 1), 1.0, 160.0),
        ],
        &[],
    )])
    .averaging;
    assert_eq!((found.below, found.above), (3, 2));
    assert!(found.enough);
}

#[test]
fn does_not_take_a_second_purchase_of_the_first_day_for_a_reinforcement() {
    let first = day(2026, 1, 5);
    let found = measured(&[line(
        "Alpha",
        vec![buy(first, 1.0, 100.0), buy(first, 1.0, 50.0)],
        &[],
    )])
    .averaging;
    assert_eq!((found.below, found.above), (0, 0));
}

#[test]
fn measures_how_long_closed_positions_were_kept() {
    let start = day(2025, 1, 6);
    let once = |name: &str, days: u64, received: f64| {
        line(
            name,
            vec![
                buy(start, 1.0, 100.0),
                sell(later(start, days), 1.0, received),
            ],
            &[],
        )
    };
    let lines = [
        once("Un", 30, 110.0),
        // Closed by two sales, the first at a loss: a gain on the whole, after 120 days.
        line(
            "Deux",
            vec![
                buy(start, 10.0, 1000.0),
                sell(later(start, 10), 5.0, 400.0),
                sell(later(start, 120), 5.0, 700.0),
            ],
            &[],
        ),
        // Bought again after being sold: two positions; the second is still open.
        line(
            "Trois",
            vec![
                buy(start, 1.0, 100.0),
                sell(later(start, 150), 1.0, 130.0),
                buy(later(start, 200), 1.0, 100.0),
            ],
            &[],
        ),
        once("Quatre", 300, 90.0),
        once("Cinq", 400, 40.0),
    ];
    let found = measured(&lines).holding_time;
    assert_eq!((found.gains, found.losses), (3, 2));
    assert!(near(found.gain_days, 120.0), "{found:?}");
    assert!(near(found.loss_days, 350.0), "{found:?}");
    assert!(found.enough);
}

/// Six purchases and six sales of 50 this year beside a line worth 1 000 all along.
fn busy() -> Vec<Line> {
    let traded = (1..=6)
        .flat_map(|month| {
            [
                buy(day(2026, month, 10), 1.0, 40.0),
                sell(day(2026, month, 20), 1.0, 50.0),
            ]
        })
        .collect();
    vec![
        line(
            "Fond",
            vec![buy(day(2024, 1, 2), 10.0, 900.0)],
            &[(day(2026, 1, 2), 100.0), (day(2026, 7, 1), 100.0)],
        ),
        line("Alpha", traded, &[]),
    ]
}

#[test]
fn gives_the_pace_the_rotation_and_the_fees_of_the_year() {
    let charge = |date, fee| Charge {
        ts: noon(date),
        fee,
        withheld: 0.0,
    };
    let charges = [
        charge(day(2025, 6, 1), 5.0),
        charge(day(2026, 1, 10), 1.0),
        charge(day(2026, 1, 20), 1.0),
    ];
    let lines = busy();
    let found = measure(Input {
        lines: &lines,
        charges: &charges,
        today: today(),
        value_now: 1000.0,
    })
    .pace;
    assert!(found.enough);
    assert!(near(Some(found.per_month), 1.0), "{found:?}");
    assert!(near(found.turnover_pct, 30.0), "{found:?}");
    assert!(near(Some(found.fees), 2.0));
    assert_eq!(found.months.len(), 24);
    let ends = (&found.months[0], &found.months[23]);
    assert_eq!((ends.0.year, ends.0.month), (2025, 1));
    assert_eq!((ends.1.year, ends.1.month), (2026, 12));
    let march = &found.months[14];
    assert_eq!((march.month, march.buys, march.sells), (3, 1, 1));
}

#[test]
fn says_nothing_without_enough_operations() {
    let found = measured(&[line(
        "Alpha",
        vec![
            buy(day(2026, 1, 5), 1.0, 100.0),
            sell(day(2026, 2, 2), 1.0, 90.0),
        ],
        &[(day(2026, 1, 5), 100.0)],
    )]);
    assert!(!found.disposition.enough && !found.after_sales.enough);
    assert!(!found.after_rise.enough && !found.averaging.enough);
    assert!(!found.holding_time.enough && !found.pace.enough);
    assert_eq!(found.question, None);
}

#[test]
fn sends_claude_the_main_figures_without_amount_name_or_date() {
    let mut lines = sellers();
    lines.extend(
        sold_then([90.0, 95.0, 104.0, 110.0, 120.0])
            .into_iter()
            .map(|line| Line {
                account: "CRYPTO".to_owned(),
                ..line
            }),
    );
    lines.push(bought_after("Zeta", 115.0));
    let found = measure(Input {
        lines: &lines,
        charges: &[],
        today: today(),
        value_now: 5000.0,
    });
    let question = found.question.unwrap();
    assert!(question.starts_with(INSTRUCTION), "{question}");
    // The five other sales, all in gain and with nothing else kept, add to the first five.
    assert!(question.contains("67 % des lignes en gain"), "{question}");
    assert!(
        question.contains("contre 10 % de celles en perte"),
        "{question}"
    );
    assert!(
        question.contains("d'achat ou de vente par mois"),
        "{question}"
    );
    for private in [
        "€", "2025", "2026", "ISIN", "Alpha", "Beta", "Titre ", "Zeta", "janv", "févr",
    ] {
        assert!(!question.contains(private), "{private} in {question}");
    }
}

#[test]
fn writes_the_numbers_the_french_way() {
    assert_eq!(
        (french(42.0), french(3.25), french(-0.04)),
        ("42".into(), "3,3".into(), "0".into())
    );
    assert_eq!((signed(4.0), signed(-2.5)), ("+4".into(), "−2,5".into()));
    assert_eq!(
        (
            duration(1.0),
            duration(45.0),
            duration(120.0),
            duration(334.0)
        ),
        (
            "1 jour".into(),
            "45 jours".into(),
            "4 mois".into(),
            "11 mois".into()
        )
    );
}
