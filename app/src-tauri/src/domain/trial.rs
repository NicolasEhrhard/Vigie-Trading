//! What could happen to a leveraged account, and what a change of its positions would do
//! (PLAN-17, « Prévoir » and « Atelier »). Pure functions: nothing here opens or closes anything.

use super::leverage::Side;
use super::margin::{judge, measure, Limits, Stake, Standing};

/// The points of the curve of a move, its two ends included.
const POINTS: usize = 201;
/// The steps of a move where the thresholds are looked for: a hundredth of a percent.
const FINE: usize = 100;
/// What a position is made smaller by at each step of `lighten`, in percent of its size.
const STEP: f64 = 5.0;

/// How the markets move against the positions.
#[derive(Debug, Clone, Copy, Default)]
pub struct Way<'a> {
    /// The only market that moves; all of them together when absent.
    pub market: Option<&'a str>,
    /// A position whose stop is reached loses that much, and gives its margin back.
    pub stops: bool,
    /// The broker asks half as much margin again.
    pub raised: bool,
}

/// What `percent` against the positions costs, and the margin they then hold. Careful in the
/// same way as `margin::breaking_move`.
pub fn after(stakes: &[Stake], percent: f64, way: &Way) -> (f64, f64) {
    let (mut loss, mut margin) = (0.0, 0.0);
    for stake in stakes {
        let moved = way.market.is_none_or(|market| stake.market == market);
        let percent = if moved { percent } else { 0.0 };
        if let Some(stop) = stake
            .stop
            .filter(|stop| way.stops && percent >= stop.distance)
        {
            loss += stop.loss;
            continue;
        }
        loss += stake.exposure * percent / 100.0;
        let grown = match stake.side {
            Side::Sell => 1.0 + percent / 100.0,
            Side::Buy => 1.0,
        };
        margin += stake.margin * grown * if way.raised { 1.5 } else { 1.0 };
    }
    (loss, margin)
}

/// An account all along a move.
#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    /// The last move of the curve, in percent.
    pub max: f64,
    /// The loss and the margin, from no move to `max`, evenly spaced.
    pub points: Vec<(f64, f64)>,
    /// The first move where nothing is available any more.
    pub empty: Option<f64>,
    /// The first one where the broker starts closing.
    pub closing: Option<f64>,
}

pub fn course(stakes: &[Stake], capital: f64, close_out: Option<f64>, way: &Way) -> Course {
    let reached = |part: f64| {
        (0..=100 * FINE)
            .map(|step| step as f64 / FINE as f64)
            .find(|percent| {
                let (loss, margin) = after(stakes, *percent, way);
                margin > 0.0 && capital - loss <= margin * part / 100.0
            })
    };
    let closing = close_out.and_then(reached);
    let max = ((closing.unwrap_or(20.0) * 1.25 / 5.0).ceil() * 5.0).clamp(10.0, 100.0);
    Course {
        max,
        points: (0..POINTS)
            .map(|index| after(stakes, max * index as f64 / (POINTS - 1) as f64, way))
            .collect(),
        empty: reached(100.0),
        closing,
    }
}

/// The families of markets a crisis moves apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Index,
    Share,
    Commodity,
    /// A pair of currencies jumps either way, and which one is named first is a convention: its
    /// move is always counted against the position.
    Currency,
    Other,
}

impl Family {
    pub const ALL: [Family; 5] = [
        Family::Index,
        Family::Share,
        Family::Commodity,
        Family::Currency,
        Family::Other,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Family::Index => "INDEX",
            Family::Share => "SHARE",
            Family::Commodity => "COMMODITY",
            Family::Currency => "CURRENCY",
            Family::Other => "OTHER",
        }
    }

    pub fn of_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.code() == code)
    }

    /// From the type of a market, as the broker names it.
    pub fn of_kind(kind: Option<&str>) -> Self {
        match kind {
            Some("INDICES" | "SECTORS") => Family::Index,
            Some("SHARES") => Family::Share,
            Some("COMMODITIES") => Family::Commodity,
            Some("CURRENCIES") => Family::Currency,
            _ => Family::Other,
        }
    }
}

/// A day of crisis: a move per family, in percent, in the order of `Family::ALL`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crisis {
    pub code: &'static str,
    pub moves: [f64; 5],
    /// The family whose move is the one of a real day (PLAN-17 D25). The others are suppositions,
    /// which the person can change.
    pub real: Option<Family>,
}

pub const CRISES: [Crisis; 4] = [
    Crisis {
        code: "CRASH",
        moves: [-12.0, -15.0, -8.0, 1.0, -12.0],
        real: Some(Family::Index),
    },
    Crisis {
        code: "OIL",
        moves: [-8.0, -9.0, -25.0, 1.0, -8.0],
        real: Some(Family::Commodity),
    },
    Crisis {
        code: "CURRENCY",
        moves: [-4.0, -5.0, 0.0, 15.0, -4.0],
        real: Some(Family::Currency),
    },
    Crisis {
        code: "REBOUND",
        moves: [9.0, 11.0, 10.0, 1.0, 9.0],
        real: None,
    },
];

/// A move the person may write for a family.
pub fn move_allowed(family: Family, percent: f64) -> bool {
    match family {
        Family::Currency => (0.0..=100.0).contains(&percent),
        _ => percent > -100.0 && percent <= 100.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Holds,
    /// Nothing available any more.
    Empty,
    Closing,
    /// More than the capital is lost.
    Ruined,
}

/// What a crisis does: its gain or loss, and where the account stands. The market jumps, so no
/// stop is counted.
pub fn crisis(
    stakes: &[Stake],
    families: &[Family],
    capital: f64,
    close_out: Option<f64>,
    moves: &[f64; 5],
) -> (f64, Outcome) {
    let (mut effect, mut margin) = (0.0, 0.0);
    for (stake, family) in stakes.iter().zip(families) {
        let written = moves[Family::ALL
            .iter()
            .position(|one| one == family)
            .unwrap_or_default()];
        let way = match stake.side {
            Side::Buy => 1.0,
            Side::Sell => -1.0,
        };
        let percent = if *family == Family::Currency {
            -way * written
        } else {
            written
        };
        effect += way * stake.exposure * percent / 100.0;
        margin += stake.margin * (1.0 + percent.max(0.0) / 100.0);
    }
    let left = capital + effect;
    let outcome = if left <= 0.0 {
        Outcome::Ruined
    } else if close_out.is_some_and(|part| margin > 0.0 && left <= margin * part / 100.0) {
        Outcome::Closing
    } else if left <= margin && margin > 0.0 {
        Outcome::Empty
    } else {
        Outcome::Holds
    };
    (effect, outcome)
}

/// How many limits are exceeded.
pub fn exceeded(stakes: &[Stake], capital: f64, close_out: Option<f64>, limits: &Limits) -> usize {
    judge(&measure(stakes, capital, close_out), limits)
        .iter()
        .filter(|standing| **standing == Standing::Over)
        .count()
}

/// How far beyond the limits, all of them added. Every position beyond its own limit counts, and
/// so does a threshold already reached, so that each step towards the limits is seen.
fn excess(stakes: &[Stake], capital: f64, close_out: Option<f64>, limits: &Limits) -> f64 {
    let beyond = |amount: f64, limit: Option<f64>| {
        limit.map_or(0.0, |limit| {
            (amount / capital * 100.0 / limit - 1.0).max(0.0)
        })
    };
    let margin: f64 = stakes.iter().map(|stake| stake.margin).sum();
    let losses = || stakes.iter().filter_map(|stake| stake.stop).map(|s| s.loss);
    let short = limits
        .movement
        .zip(close_out)
        .map_or(0.0, |(percent, part)| {
            let (loss, margin) = after(stakes, percent, &Way::default());
            ((loss + margin * part / 100.0 - capital) / capital).max(0.0)
        });
    beyond(margin, limits.margin)
        + beyond(losses().sum(), limits.all_stops)
        + losses()
            .map(|loss| beyond(loss, limits.one_stop))
            .sum::<f64>()
        + short
}

/// Makes the positions smaller, a twentieth at a time, until no limit is exceeded: each time the
/// one that comes closest to the limits for each unit of exposure given up. A good way, not
/// always the best. `kept`: the percent of each position the search starts from. `stakes_at`: the
/// positions for such percents. `None` when even closing them all is not enough.
pub fn lighten(
    kept: &[f64],
    exposures: &[f64],
    capital: f64,
    close_out: Option<f64>,
    limits: &Limits,
    stakes_at: impl Fn(&[f64]) -> Option<Vec<Stake>>,
) -> Option<Vec<f64>> {
    let mut kept = kept.to_vec();
    loop {
        let stakes = stakes_at(&kept)?;
        if exceeded(&stakes, capital, close_out, limits) == 0 {
            return Some(kept);
        }
        let before = excess(&stakes, capital, close_out, limits);
        let mut best: Option<(usize, f64)> = None;
        for index in 0..kept.len() {
            if kept[index] <= 0.0 || exposures[index] <= 0.0 {
                continue;
            }
            let mut tried = kept.clone();
            tried[index] = (kept[index] - STEP).max(0.0);
            let given_up = exposures[index] * (kept[index] - tried[index]);
            let gained = before - excess(&stakes_at(&tried)?, capital, close_out, limits);
            let worth = gained / given_up;
            if worth > 0.0 && best.is_none_or(|(_, most)| worth > most) {
                best = Some((index, worth));
            }
        }
        let (index, _) = best?;
        kept[index] = (kept[index] - STEP).max(0.0);
    }
}

/// The biggest size that `fits`, rounded down to the hundredth, or finer when the market takes
/// smaller sizes. `None` when it would be under the smallest one of the market.
pub fn biggest(smallest: Option<f64>, fits: impl Fn(f64) -> bool) -> Option<f64> {
    let smallest = smallest.filter(|size| *size > 0.0);
    let grid = smallest.map_or(100.0, |size| {
        10_f64.powf((-size.log10()).ceil().clamp(2.0, 6.0))
    });
    let (mut low, mut high) = (0.0, 1.0 / grid);
    if !fits(high) {
        return None;
    }
    while fits(high) {
        low = high;
        high *= 2.0;
        if high > 1e9 {
            return None;
        }
    }
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    let size = (low * grid + 1e-6).floor() / grid;
    (size > 0.0 && smallest.is_none_or(|smallest| size >= smallest)).then_some(size)
}

#[cfg(test)]
mod tests {
    use super::super::margin::{breaking_move, stop_of};
    use super::*;

    /// 10 000 of exposure, 1 000 of margin, a stop at 2 %.
    fn stake(market: &str, side: Side) -> Stake {
        let stop = if side == Side::Buy { 98.0 } else { 102.0 };
        Stake {
            market: market.into(),
            side,
            exposure: 10_000.0,
            margin: 1_000.0,
            stop: stop_of(side, 100.0, stop, 10_000.0),
        }
    }

    fn resized(stakes: &[Stake], kept: &[f64]) -> Vec<Stake> {
        stakes
            .iter()
            .zip(kept)
            .filter(|(_, kept)| **kept > 0.0)
            .map(|(stake, kept)| stake.resized(kept / 100.0))
            .collect()
    }

    #[test]
    fn a_move_costs_the_exposure_and_a_stop_gives_the_margin_back() {
        let both = [stake("A", Side::Buy), stake("B", Side::Sell)];
        assert_eq!(after(&both, 5.0, &Way::default()), (1_000.0, 2_050.0));
        let alone = Way {
            market: Some("A"),
            ..Way::default()
        };
        assert_eq!(after(&both, 5.0, &alone), (500.0, 2_000.0));
        let stops = Way {
            stops: true,
            ..Way::default()
        };
        let (loss, margin) = after(&both, 5.0, &stops);
        assert!((loss - 400.0).abs() < 1e-9 && margin == 0.0);
        let raised = Way {
            raised: true,
            ..Way::default()
        };
        assert_eq!(after(&both, 0.0, &raised), (0.0, 3_000.0));
    }

    #[test]
    fn the_course_meets_the_thresholds_where_the_first_view_says() {
        let stakes = [stake("A", Side::Buy), stake("B", Side::Sell)];
        let course_ = course(&stakes, 3_000.0, Some(50.0), &Way::default());
        let exact = breaking_move(&stakes, 3_000.0, 50.0, None).unwrap();
        assert!((course_.closing.unwrap() - exact).abs() <= 0.01);
        assert!(course_.empty.unwrap() < course_.closing.unwrap());
        assert_eq!((course_.points.len(), course_.points[0].0), (201, 0.0));
        assert!((course_.points[200].0 - 20_000.0 * course_.max / 100.0).abs() < 1e-6);
        // Every stop closes before: the threshold is never reached.
        let stops = Way {
            stops: true,
            ..Way::default()
        };
        assert_eq!(course(&stakes, 3_000.0, Some(50.0), &stops).closing, None);
        assert_eq!(
            course(&stakes, 3_000.0, None, &Way::default()).closing,
            None
        );
    }

    #[test]
    fn a_crisis_follows_the_side_except_for_a_currency() {
        let moves = CRISES[0].moves;
        let one =
            |side, family| crisis(&[stake("A", side)], &[family], 1_600.0, Some(50.0), &moves);
        assert_eq!(one(Side::Buy, Family::Index), (-1_200.0, Outcome::Closing));
        assert_eq!(one(Side::Sell, Family::Index), (1_200.0, Outcome::Holds));
        assert_eq!(one(Side::Buy, Family::Share), (-1_500.0, Outcome::Closing));
        assert_eq!(one(Side::Buy, Family::Commodity), (-800.0, Outcome::Empty));
        // Against the position, whichever its side.
        assert_eq!(one(Side::Buy, Family::Currency).0, -100.0);
        assert_eq!(one(Side::Sell, Family::Currency).0, -100.0);
        let ruined = crisis(
            &[stake("A", Side::Buy)],
            &[Family::Index],
            1_000.0,
            None,
            &moves,
        );
        assert_eq!(ruined.1, Outcome::Ruined);
        assert_eq!(Family::of_kind(Some("SHARES")), Family::Share);
        assert_eq!(Family::of_kind(None), Family::Other);
        assert!(!move_allowed(Family::Currency, -1.0) && !move_allowed(Family::Index, -100.0));
        assert!(!move_allowed(Family::Index, f64::NAN));
    }

    #[test]
    fn lightening_stops_as_soon_as_the_limits_are_kept() {
        let stakes = [stake("A", Side::Buy), stake("B", Side::Buy)];
        let exposures = [10_000.0; 2];
        let light = |capital, limits: &Limits, start: &[f64]| {
            lighten(start, &exposures, capital, Some(50.0), limits, |kept| {
                Some(resized(&stakes, kept))
            })
        };
        let margin = Limits {
            margin: Some(50.0),
            ..Limits::default()
        };
        assert_eq!(light(4_000.0, &margin, &[100.0; 2]), Some(vec![100.0; 2]));
        let kept = light(3_000.0, &margin, &[100.0; 2]).unwrap();
        assert_eq!(kept.iter().sum::<f64>(), 150.0);
        // Two positions as risky as each other: both have to go down, one step at a time.
        let one_stop = Limits {
            one_stop: Some(5.0),
            ..Limits::default()
        };
        assert_eq!(light(2_000.0, &one_stop, &[100.0; 2]), Some(vec![50.0; 2]));
        // The threshold is already reached: the first steps change nothing to the measure.
        let movement = Limits {
            movement: Some(10.0),
            ..Limits::default()
        };
        let kept = light(500.0, &movement, &[100.0; 2]).unwrap();
        assert!(exceeded(&resized(&stakes, &kept), 500.0, Some(50.0), &movement) == 0);
        assert!(kept.iter().sum::<f64>() > 0.0);
        // A position of the trial that is not among them exceeds the limits by itself.
        let stuck = lighten(
            &[100.0],
            &[10_000.0],
            1_000.0,
            Some(50.0),
            &margin,
            |kept| {
                let mut all = resized(&stakes[..1], kept);
                all.push(stake("C", Side::Buy));
                Some(all)
            },
        );
        assert_eq!(stuck, None);
    }

    #[test]
    fn the_biggest_size_is_rounded_down_and_never_under_the_smallest() {
        assert_eq!(biggest(None, |size| size <= 3.456), Some(3.45));
        assert_eq!(biggest(Some(0.5), |size| size <= 3.0), Some(3.0));
        assert_eq!(biggest(Some(0.5), |size| size <= 0.4), None);
        assert_eq!(biggest(Some(0.001), |size| size <= 0.0056), Some(0.005));
        assert_eq!(biggest(None, |_| false), None);
        assert_eq!(biggest(None, |_| true), None);
    }
}
