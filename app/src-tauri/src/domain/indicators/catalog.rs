//! Every indicator the chart offers: its names, settings, lines and computation. The screen
//! reads this list, so an indicator is added here and nowhere else.

use serde::Serialize;

use super::math::*;
use super::studies::{self as study, Bars};
use super::{atr, bollinger, macd, rsi, sma as average, stochastic, Line};

#[derive(Serialize)]
pub struct Field {
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    /// 1 asks for a whole number.
    pub step: f64,
    pub default: f64,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Line,
    /// Bars from zero, in the colour of a rise or of a fall.
    Histogram,
    Points,
    /// A line that stops where there is no value instead of joining the next one.
    Broken,
    /// Flat levels, with nothing drawn from one to the next.
    Steps,
}

#[derive(Serialize, Clone, Copy)]
pub struct Series {
    pub name: &'static str,
    /// Index of its colour in `colours`.
    pub slot: usize,
    pub style: Style,
    /// What the tooltip calls it; empty for the name of the indicator, absent to leave it out.
    pub legend: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Colour {
    pub label: &'static str,
    /// Theme variable used while the user has not chosen a colour.
    pub fallback: &'static str,
}

type Compute = fn(&Bars, &[f64]) -> Vec<Line>;

#[derive(Serialize)]
pub struct Definition {
    pub kind: &'static str,
    /// Name offered in the list.
    pub name: &'static str,
    /// Name on the pill, before the settings.
    pub short: &'static str,
    /// Other words the search finds it with.
    pub search: &'static str,
    pub fields: &'static [Field],
    pub colours: &'static [Colour],
    pub series: &'static [Series],
    /// Drawn in its own pane under the prices.
    pub pane: bool,
    /// Dashed marks across the pane.
    pub levels: &'static [f64],
    pub decimals: u8,
    #[serde(skip)]
    pub compute: Compute,
}

impl Definition {
    const fn pane(mut self) -> Self {
        self.pane = true;
        self
    }
    const fn levels(mut self, levels: &'static [f64]) -> Self {
        self.levels = levels;
        self
    }
    /// Shown without decimals.
    const fn whole(mut self) -> Self {
        self.decimals = 0;
        self
    }
    /// Small values: ratios and the like.
    const fn precise(mut self) -> Self {
        self.decimals = 4;
        self
    }
    const fn search(mut self, words: &'static str) -> Self {
        self.search = words;
        self
    }
}

const fn def(
    kind: &'static str,
    name: &'static str,
    short: &'static str,
    fields: &'static [Field],
    colours: &'static [Colour],
    series: &'static [Series],
    compute: Compute,
) -> Definition {
    Definition {
        kind,
        name,
        short,
        search: "",
        fields,
        colours,
        series,
        pane: false,
        levels: &[],
        decimals: 2,
        compute,
    }
}

const fn field(label: &'static str, min: f64, max: f64, step: f64, default: f64) -> Field {
    Field {
        label,
        min,
        max,
        step,
        default,
    }
}
const fn length(label: &'static str, default: f64) -> Field {
    field(label, 2.0, 400.0, 1.0, default)
}
const fn period(default: f64) -> Field {
    length("Période", default)
}
const fn smoothing(label: &'static str, default: f64) -> Field {
    field(label, 1.0, 100.0, 1.0, default)
}
const fn factor(default: f64) -> Field {
    field("Multiplicateur", 0.5, 10.0, 0.1, default)
}

const fn colour(label: &'static str, fallback: &'static str) -> Colour {
    Colour { label, fallback }
}
const fn series(
    name: &'static str,
    slot: usize,
    style: Style,
    legend: Option<&'static str>,
) -> Series {
    Series {
        name,
        slot,
        style,
        legend,
    }
}
const fn line(name: &'static str, slot: usize, legend: &'static str) -> Series {
    series(name, slot, Style::Line, Some(legend))
}
const fn silent(name: &'static str, slot: usize) -> Series {
    series(name, slot, Style::Line, None)
}
const fn bars(name: &'static str, legend: Option<&'static str>) -> Series {
    series(name, 0, Style::Histogram, legend)
}
const fn points(name: &'static str, slot: usize, legend: &'static str) -> Series {
    series(name, slot, Style::Points, Some(legend))
}
const fn steps(name: &'static str, slot: usize, legend: &'static str) -> Series {
    series(name, slot, Style::Steps, Some(legend))
}
const fn broken(name: &'static str, slot: usize, legend: &'static str) -> Series {
    series(name, slot, Style::Broken, Some(legend))
}

/// One average over the prices: the screen gives each its own colour.
const AVERAGE: &[Colour] = &[colour("Courbe", "--mm1")];
const ONE: &[Colour] = &[colour("Courbe", "--mm2")];
const BARS: &[Colour] = &[];
const SIGNAL: &[Colour] = &[colour("Courbe", "--mm1"), colour("Signal", "--laiton")];
const BANDS: &[Colour] = &[colour("Bandes", "--texte-3")];
const UP_DOWN: &[Colour] = &[
    colour("Haussier", "--hausse"),
    colour("Baissier", "--baisse"),
];
const TWO: &[Colour] = &[colour("Première", "--mm1"), colour("Seconde", "--laiton")];

const VALUE: &[Series] = &[line("value", 0, "")];
const HISTOGRAM: &[Series] = &[bars("histogram", Some(""))];
const WITH_SIGNAL: &[Series] = &[line("value", 0, ""), line("signal", 1, "Signal")];
const OSCILLATOR: &[Series] = &[
    line("value", 0, ""),
    line("signal", 1, "Signal"),
    bars("histogram", None),
];
const CHANNEL: &[Series] = &[line("upper", 0, "haut"), line("lower", 0, "bas")];
const CHANNEL_MIDDLE: &[Series] = &[
    line("upper", 0, "haut"),
    silent("middle", 0),
    line("lower", 0, "bas"),
];
const STOPS: &[Series] = &[broken("up", 0, "support"), broken("down", 1, "résistance")];

/// A whole setting.
fn n(settings: &[f64], index: usize) -> usize {
    settings[index] as usize
}

fn one(values: Line) -> Vec<Line> {
    vec![values]
}

fn around(middle: Line, spread: &Line, factor: f64) -> Vec<Line> {
    let upper = zip(&middle, spread, |m, s| m + factor * s);
    let lower = zip(&middle, spread, |m, s| m - factor * s);
    vec![upper, middle, lower]
}

#[rustfmt::skip]
pub static CATALOG: &[Definition] = &[
    // Averages
    def("SMA", "Moyenne mobile", "MM", &[period(20.0)], AVERAGE, VALUE,
        |b, s| one(average(&b.c, n(s, 0)))).search("sma simple moving average"),
    def("EMA", "Moyenne mobile exponentielle", "MME", &[period(20.0)], AVERAGE, VALUE,
        |b, s| one(super::ema(&b.c, n(s, 0)))).search("ema exponential"),
    def("WMA", "Moyenne mobile pondérée", "MMP", &[period(20.0)], AVERAGE, VALUE,
        |b, s| one(wma(&b.close(), n(s, 0)))).search("wma weighted"),
    def("VWMA", "Moyenne mobile pondérée par le volume", "VWMA", &[period(20.0)], AVERAGE, VALUE,
        |b, s| one(vwma(&b.close(), &b.v, n(s, 0)))),
    def("HMA", "Moyenne mobile de Hull", "HMA", &[period(9.0)], AVERAGE, VALUE,
        |b, s| one(hma(&b.close(), n(s, 0)))).search("hull"),
    def("SMMA", "Moyenne mobile lissée", "SMMA", &[period(7.0)], AVERAGE, VALUE,
        |b, s| one(rma(&b.close(), n(s, 0)))).search("smoothed rma"),
    def("DEMA", "Moyenne mobile exponentielle double", "DEMA", &[period(9.0)], AVERAGE, VALUE,
        |b, s| one(study::double_ema(&b.close(), n(s, 0)))).search("double ema"),
    def("TEMA", "Moyenne mobile exponentielle triple", "TEMA", &[period(9.0)], AVERAGE, VALUE,
        |b, s| one(study::triple_ema(&b.close(), n(s, 0)))).search("triple ema"),
    def("LSMA", "Moyenne mobile des moindres carrés", "LSMA", &[period(25.0)], AVERAGE, VALUE,
        |b, s| one(study::least_squares(&b.close(), n(s, 0)))).search("least squares courbe de régression linéaire"),
    def("ALMA", "Moyenne mobile d'Arnaud Legoux", "ALMA",
        &[period(9.0), field("Décalage", 0.0, 1.0, 0.05, 0.85), field("Sigma", 1.0, 20.0, 0.5, 6.0)], AVERAGE, VALUE,
        |b, s| one(study::arnaud_legoux(b, n(s, 0), s[1], s[2]))),
    def("KAMA", "Moyenne mobile adaptative de Kaufman", "KAMA", &[period(10.0)], AVERAGE, VALUE,
        |b, s| one(study::kaufman(b, n(s, 0)))).search("kaufman adaptive"),
    def("MCGINLEY", "McGinley Dynamic", "McGinley", &[period(14.0)], AVERAGE, VALUE,
        |b, s| one(study::mcginley(b, n(s, 0)))),
    def("DMA", "Moyenne mobile décalée", "MM décalée", &[period(20.0), smoothing("Décalage", 5.0)], AVERAGE, VALUE,
        |b, s| one(ahead(&sma(&b.close(), n(s, 0)), n(s, 1)))).search("displaced"),
    def("MACROSS", "Croisement de moyennes mobiles", "Croisement MM",
        &[length("Moyenne rapide", 9.0), length("Moyenne lente", 21.0)], TWO, &[line("fast", 0, "rapide"), line("slow", 1, "lente")],
        |b, s| vec![average(&b.c, n(s, 0)), average(&b.c, n(s, 1))]).search("ma cross"),
    def("EMACROSS", "Croisement de moyennes mobiles exponentielles", "Croisement MME",
        &[length("Moyenne rapide", 9.0), length("Moyenne lente", 21.0)], TWO, &[line("fast", 0, "rapide"), line("slow", 1, "lente")],
        |b, s| vec![super::ema(&b.c, n(s, 0)), super::ema(&b.c, n(s, 1))]).search("ema cross"),
    def("MARIBBON", "Ruban de moyennes mobiles", "Ruban",
        &[length("Première", 20.0), length("Deuxième", 50.0), length("Troisième", 100.0), length("Quatrième", 200.0)],
        &[colour("Première", "--mm1"), colour("Deuxième", "--laiton"), colour("Troisième", "--mm2"), colour("Quatrième", "--texte-2")],
        &[line("first", 0, "1"), line("second", 1, "2"), line("third", 2, "3"), line("fourth", 3, "4")],
        |b, s| (0..4).map(|i| average(&b.c, n(s, i))).collect()).search("ribbon"),
    def("GUPPY", "Moyennes mobiles multiples de Guppy", "Guppy", &[],
        &[colour("Courtes", "--mm1"), colour("Longues", "--laiton")],
        &[silent("s1", 0), silent("s2", 0), silent("s3", 0), silent("s4", 0), silent("s5", 0), silent("s6", 0),
          silent("l1", 1), silent("l2", 1), silent("l3", 1), silent("l4", 1), silent("l5", 1), silent("l6", 1)],
        |b, _| [3, 5, 8, 10, 12, 15, 30, 35, 40, 45, 50, 60].iter().map(|&p| super::ema(&b.c, p)).collect()).search("gmma"),

    // Bands and channels
    def("BOLL", "Bandes de Bollinger", "Bollinger", &[period(20.0), field("Écart-type", 0.5, 5.0, 0.5, 2.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| { let r = bollinger(&b.c, n(s, 0), s[1]); vec![r.upper, r.middle, r.lower] }),
    def("SEBANDS", "Bandes d'erreur standard", "Erreur standard",
        &[period(21.0), factor(2.0), smoothing("Lissage", 3.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| study::standard_error_bands(b, n(s, 0), s[1], n(s, 2))).search("standard error bands"),
    def("ENVELOPE", "Enveloppe", "Enveloppe", &[period(20.0), field("Écart (%)", 0.1, 50.0, 0.1, 10.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| { let m = average(&b.c, n(s, 0)); let spread = map(&m, |v| v / 100.0); around(m, &spread, s[1]) }).search("envelope"),
    def("MACHANNEL", "Canal de moyenne mobile", "Canal MM", &[period(20.0)], BANDS, CHANNEL,
        |b, s| vec![average(&b.h, n(s, 0)), average(&b.l, n(s, 0))]).search("moving average channel"),
    def("PRICECHANNEL", "Canal de prix", "Canal de prix", &[period(20.0)], BANDS, CHANNEL,
        |b, s| vec![highest(&lag(&b.high(), 1), n(s, 0)), lowest(&lag(&b.low(), 1), n(s, 0))]).search("price channel"),
    def("DONCHIAN", "Canaux de Donchian", "Donchian", &[period(20.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| { let (h, l) = (highest(&b.high(), n(s, 0)), lowest(&b.low(), n(s, 0)));
                 let m = zip(&h, &l, |h, l| (h + l) / 2.0); vec![h, m, l] }),
    def("KELTNER", "Canaux de Keltner", "Keltner", &[period(20.0), factor(2.0), length("Période ATR", 10.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| around(super::ema(&b.c, n(s, 0)), &b.atr(n(s, 2)), s[1])),
    def("REGCHANNEL", "Canal de régression linéaire", "Régression", &[period(100.0), factor(2.0)], BANDS, CHANNEL_MIDDLE,
        |b, s| study::regression_channel(b, n(s, 0), s[1])).search("linear regression channel"),

    // Trend, over the prices
    def("ICHIMOKU", "Nuage Ichimoku", "Ichimoku",
        &[length("Tenkan", 9.0), length("Kijun", 26.0), length("Senkou B", 52.0), length("Décalage", 26.0)],
        &[colour("Tenkan", "--mm1"), colour("Kijun", "--laiton"), colour("Chikou", "--texte-2"), colour("Senkou A", "--hausse"), colour("Senkou B", "--baisse")],
        &[line("tenkan", 0, "Tenkan"), line("kijun", 1, "Kijun"), line("chikou", 2, "Chikou"), line("spanA", 3, "Senkou A"), line("spanB", 4, "Senkou B")],
        |b, s| study::ichimoku(b, n(s, 0), n(s, 1), n(s, 2), n(s, 3))).search("kumo cloud"),
    def("ALLIGATOR", "Alligator de Williams", "Alligator", &[],
        &[colour("Mâchoire", "--mm1"), colour("Dents", "--baisse"), colour("Lèvres", "--hausse")],
        &[line("jaw", 0, "mâchoire"), line("teeth", 1, "dents"), line("lips", 2, "lèvres")],
        |b, _| study::alligator(b)),
    def("FRACTALS", "Fractales de Williams", "Fractales", &[], UP_DOWN, &[points("up", 0, "sommet"), points("down", 1, "creux")],
        |b, _| study::fractals(b)).search("williams fractals"),
    def("PSAR", "SAR parabolique", "SAR",
        &[field("Début", 0.01, 0.2, 0.01, 0.02), field("Pas", 0.01, 0.2, 0.01, 0.02), field("Maximum", 0.05, 0.5, 0.01, 0.2)],
        ONE, &[points("value", 0, "")],
        |b, s| one(study::parabolic_sar(b, s[0], s[1], s[2]))).search("parabolic stop and reverse"),
    def("SUPERTREND", "SuperTrend", "SuperTrend", &[length("Période ATR", 10.0), factor(3.0)], UP_DOWN, STOPS,
        |b, s| study::supertrend(b, n(s, 0), s[1])),
    def("VSTOP", "Volatility Stop", "Volatility Stop", &[period(20.0), factor(2.0)], UP_DOWN, STOPS,
        |b, s| study::volatility_stop(b, n(s, 0), s[1])).search("stop de volatilité"),
    def("CKSTOP", "Chande Kroll Stop", "Chande Kroll", &[period(10.0), factor(1.0), smoothing("Lissage", 9.0)], UP_DOWN,
        &[line("short", 1, "vente"), line("long", 0, "achat")],
        |b, s| study::chande_kroll(b, n(s, 0), s[1], n(s, 2))),
    def("CHANDELIER", "Chandelier Exit", "Chandelier", &[period(22.0), factor(3.0)], UP_DOWN,
        &[line("long", 0, "achat"), line("short", 1, "vente")],
        |b, s| study::chandelier(b, n(s, 0), s[1])).search("sortie en chandelier"),
    def("ZIGZAG", "Zig Zag", "Zig Zag", &[field("Mouvement (%)", 0.1, 50.0, 0.1, 5.0)], ONE, VALUE,
        |b, s| one(study::zig_zag(b, s[0]))),

    // Levels and prices
    def("VWAP", "VWAP (prix moyen pondéré par le volume)", "VWAP", &[], AVERAGE, VALUE,
        |b, _| one(study::vwap(b))),
    def("PIVOTS", "Points pivots", "Pivots", &[],
        &[colour("Pivot", "--laiton"), colour("Résistances", "--baisse"), colour("Supports", "--hausse")],
        &[steps("p", 0, "P"), steps("r1", 1, "R1"), steps("s1", 2, "S1"), steps("r2", 1, "R2"),
          steps("s2", 2, "S2"), steps("r3", 1, "R3"), steps("s3", 2, "S3")],
        |b, _| study::pivots(b)).search("pivot points support résistance"),
    def("HIGHLOW52", "Plus haut et plus bas sur 52 semaines", "52 semaines", &[], UP_DOWN,
        &[line("high", 0, "haut"), line("low", 1, "bas")],
        |b, _| study::year_range(b)).search("52 week high low"),
    def("MEDIANPRICE", "Prix médian", "Prix médian", &[], AVERAGE, VALUE,
        |b, _| one(b.median())).search("median price"),
    def("TYPICALPRICE", "Prix typique", "Prix typique", &[], AVERAGE, VALUE,
        |b, _| one(b.typical())).search("typical price"),
    def("AVERAGEPRICE", "Prix moyen", "Prix moyen", &[], AVERAGE, VALUE,
        |b, _| one(zip(&add(&b.open(), &b.close()), &add(&b.high(), &b.low()), |a, c| (a + c) / 4.0))).search("average price ohlc"),

    // Momentum
    def("RSI", "RSI (indice de force relative)", "RSI", &[period(14.0)], ONE, VALUE,
        |b, s| one(rsi(&b.c, n(s, 0)))).pane().levels(&[30.0, 70.0]).whole().search("relative strength index"),
    def("MACD", "MACD", "MACD", &[period(12.0), length("Moyenne lente", 26.0), length("Signal", 9.0)],
        &[colour("MACD", "--mm1"), colour("Signal", "--laiton")],
        &[line("macd", 0, "MACD"), line("signal", 1, "Signal"), bars("histogram", None)],
        |b, s| { let r = macd(&b.c, n(s, 0), n(s, 1), n(s, 2)); vec![r.macd, r.signal, r.histogram] }).pane(),
    def("STOCH", "Stochastique", "Stochastique", &[period(14.0), smoothing("Lissage %K", 3.0), smoothing("Lissage %D", 3.0)],
        &[colour("%K", "--mm1"), colour("%D", "--laiton")], &[line("k", 0, "%K"), line("d", 1, "%D")],
        |b, s| { let r = stochastic(&b.h, &b.l, &b.c, n(s, 0), n(s, 1), n(s, 2)); vec![r.k, r.d] })
        .pane().levels(&[20.0, 80.0]).whole().search("stochastic"),
    def("STOCHRSI", "RSI stochastique", "Stoch RSI",
        &[length("Période RSI", 14.0), length("Période stochastique", 14.0), smoothing("Lissage %K", 3.0), smoothing("Lissage %D", 3.0)],
        &[colour("%K", "--mm1"), colour("%D", "--laiton")], &[line("k", 0, "%K"), line("d", 1, "%D")],
        |b, s| study::stochastic_rsi(b, n(s, 0), n(s, 1), n(s, 2), n(s, 3))).pane().levels(&[20.0, 80.0]).whole().search("stochastic rsi"),
    def("CRSI", "Connors RSI", "Connors RSI", &[period(3.0), length("Série", 2.0), length("Rang", 100.0)], ONE, VALUE,
        |b, s| one(study::connors_rsi(b, n(s, 0), n(s, 1), n(s, 2)))).pane().levels(&[30.0, 70.0]).whole(),
    def("CCI", "Commodity Channel Index", "CCI", &[period(20.0)], ONE, VALUE,
        |b, s| one(study::cci(b, n(s, 0)))).pane().levels(&[-100.0, 100.0]),
    def("CMO", "Chande Momentum Oscillator", "CMO", &[period(9.0)], ONE, VALUE,
        |b, s| one(study::chande_momentum(b, n(s, 0)))).pane().levels(&[-50.0, 50.0]),
    def("MOM", "Momentum", "Momentum", &[period(10.0)], ONE, VALUE,
        |b, s| one(change(&b.close(), n(s, 0)))).pane().levels(&[0.0]),
    def("ROC", "Rate of Change (taux de variation)", "ROC", &[period(9.0)], ONE, VALUE,
        |b, s| one(study::roc(b, n(s, 0)))).pane().levels(&[0.0]),
    def("WILLR", "Williams %R", "%R", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::williams_r(b, n(s, 0)))).pane().levels(&[-80.0, -20.0]).whole(),
    def("UO", "Oscillateur ultime", "Ultimate", &[length("Courte", 7.0), length("Moyenne", 14.0), length("Longue", 28.0)], ONE, VALUE,
        |b, s| one(study::ultimate(b, n(s, 0), n(s, 1), n(s, 2)))).pane().levels(&[30.0, 70.0]).search("ultimate oscillator"),
    def("AO", "Awesome Oscillator", "AO", &[], BARS, HISTOGRAM,
        |b, _| one(study::awesome(b))).pane(),
    def("AC", "Accelerator Oscillator", "AC", &[], BARS, HISTOGRAM,
        |b, _| { let a = study::awesome(b); one(sub(&a, &sma(&a, 5))) }).pane().search("oscillateur accélérateur"),
    def("GATOR", "Gator Oscillator", "Gator", &[], BARS, &[bars("upper", Some("haut")), bars("lower", Some("bas"))],
        |b, _| study::gator(b)).pane(),
    def("BOP", "Balance of Power (équilibre des forces)", "BOP", &[], ONE, VALUE,
        |b, _| one(study::balance_of_power(b))).pane().levels(&[0.0]),
    def("BULLBEAR", "Bull Bear Power (Elder-Ray)", "Bull Bear", &[period(13.0)], BARS, HISTOGRAM,
        |b, s| { let m = super::ema(&b.c, n(s, 0)); one(add(&sub(&b.high(), &m), &sub(&b.low(), &m))) }).pane().search("elder ray"),
    def("FISHER", "Transformée de Fisher", "Fisher", &[period(9.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::fisher(b, n(s, 0))).pane().levels(&[0.0]).search("fisher transform"),
    def("KST", "Know Sure Thing", "KST", &[length("Signal", 9.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::know_sure_thing(b, n(s, 0))).pane().levels(&[0.0]),
    def("COPPOCK", "Courbe de Coppock", "Coppock", &[period(10.0), length("ROC long", 14.0), length("ROC court", 11.0)], ONE, VALUE,
        |b, s| one(wma(&add(&study::roc(b, n(s, 1)), &study::roc(b, n(s, 2))), n(s, 0)))).pane().levels(&[0.0]),
    def("DPO", "Detrended Price Oscillator", "DPO", &[period(21.0)], ONE, VALUE,
        |b, s| one(study::detrended(b, n(s, 0)))).pane().levels(&[0.0]),
    def("PPO", "Price Oscillator (PPO)", "PPO",
        &[length("Moyenne rapide", 12.0), length("Moyenne lente", 26.0), length("Signal", 9.0)], SIGNAL, OSCILLATOR,
        |b, s| study::price_oscillator(&b.close(), n(s, 0), n(s, 1), n(s, 2))).pane(),
    def("TRIX", "TRIX", "TRIX", &[period(18.0)], ONE, VALUE,
        |b, s| one(study::trix(b, n(s, 0)))).pane().levels(&[0.0]),
    def("TSI", "True Strength Index", "TSI",
        &[length("Longue", 25.0), length("Courte", 13.0), length("Signal", 13.0)], SIGNAL, WITH_SIGNAL,
        |b, s| { let v = map(&study::true_strength(b, n(s, 0), n(s, 1)), |v| v * 100.0);
                 let g = ema(&v, n(s, 2)); vec![v, g] }).pane().levels(&[0.0]),
    def("SMII", "SMI Ergodic Indicator", "SMI Ergodic",
        &[length("Longue", 20.0), length("Courte", 5.0), length("Signal", 5.0)], SIGNAL, WITH_SIGNAL,
        |b, s| { let v = study::true_strength(b, n(s, 0), n(s, 1)); let g = ema(&v, n(s, 2)); vec![v, g] })
        .pane().precise(),
    def("SMIO", "SMI Ergodic Oscillator", "SMI Oscillator",
        &[length("Longue", 20.0), length("Courte", 5.0), length("Signal", 5.0)], BARS, HISTOGRAM,
        |b, s| { let v = study::true_strength(b, n(s, 0), n(s, 1)); one(sub(&v, &ema(&v, n(s, 2)))) })
        .pane().precise(),
    def("SMI", "Stochastic Momentum Index", "SMI", &[period(10.0), length("Lissage", 3.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::stochastic_momentum(b, n(s, 0), n(s, 1))).pane().levels(&[-40.0, 40.0]),
    def("RVGI", "Relative Vigor Index", "RVGI", &[period(10.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::relative_vigor(b, n(s, 0))).pane().precise().search("indice de vigueur relative"),

    // Trend, under the prices
    def("DMI", "Directional Movement Index (DMI)", "DMI", &[period(14.0), length("Lissage ADX", 14.0)],
        &[colour("+DI", "--hausse"), colour("−DI", "--baisse"), colour("ADX", "--laiton")],
        &[line("plus", 0, "+DI"), line("minus", 1, "−DI"), line("adx", 2, "ADX")],
        |b, s| study::directional(b, n(s, 0), n(s, 1)).into()).pane().search("mouvement directionnel"),
    def("ADX", "Average Directional Index (ADX)", "ADX", &[period(14.0), length("Lissage", 14.0)], ONE, VALUE,
        |b, s| { let [_, _, a] = study::directional(b, n(s, 0), n(s, 1)); one(a) }).pane().levels(&[25.0]),
    def("AROON", "Aroon", "Aroon", &[period(14.0)], UP_DOWN, &[line("up", 0, "Aroon haut"), line("down", 1, "Aroon bas")],
        |b, s| study::aroon(b, n(s, 0)).into()).pane().whole(),
    def("AROONOSC", "Oscillateur Aroon", "Aroon Osc.", &[period(14.0)], BARS, HISTOGRAM,
        |b, s| { let [u, d] = study::aroon(b, n(s, 0)); one(sub(&u, &d)) }).pane().whole(),
    def("VORTEX", "Vortex Indicator", "Vortex", &[period(14.0)], UP_DOWN, &[line("plus", 0, "VI+"), line("minus", 1, "VI−")],
        |b, s| study::vortex(b, n(s, 0))).pane(),
    def("TRENDSTRENGTH", "Trend Strength Index", "Force de tendance", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::trend_strength(b, n(s, 0)))).pane().levels(&[0.0]),
    def("CHOP", "Choppiness Index", "Choppiness", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::choppiness(b, n(s, 0)))).pane().levels(&[38.2, 61.8]),
    def("CHOPZONE", "Chop Zone", "Chop Zone", &[], BARS, HISTOGRAM,
        |b, _| one(study::chop_zone(b))).pane().whole(),
    def("MASS", "Mass Index", "Mass Index", &[period(25.0)], ONE, VALUE,
        |b, s| one(study::mass_index(b, n(s, 0)))).pane().levels(&[26.5, 27.0]),
    def("QSTICK", "Qstick", "Qstick", &[period(14.0)], BARS, HISTOGRAM,
        |b, s| one(sma(&sub(&b.close(), &b.open()), n(s, 0)))).pane(),
    def("ASI", "Accumulative Swing Index", "ASI", &[field("Mouvement limite", 0.1, 10000.0, 0.1, 10.0)], ONE, VALUE,
        |b, s| one(study::accumulative_swing(b, s[0]))).pane(),
    def("ADVDEC", "Advance/Decline", "Advance/Decline", &[period(10.0)], ONE, VALUE,
        |b, s| one(study::advance_decline(b, n(s, 0)))).pane().levels(&[1.0]),
    def("MAJORITY", "Majority Rule", "Majority Rule", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::majority_rule(b, n(s, 0)))).pane().levels(&[50.0]).whole(),

    // Volatility
    def("ATR", "ATR (amplitude moyenne)", "ATR", &[period(14.0)], ONE, VALUE,
        |b, s| one(atr(&b.h, &b.l, &b.c, n(s, 0)))).pane().search("average true range"),
    def("ADR", "Average Day Range (amplitude des bougies)", "ADR", &[period(14.0)], ONE, VALUE,
        |b, s| one(sma(&sub(&b.high(), &b.low()), n(s, 0)))).pane(),
    def("BOLLPB", "Bollinger %B", "%B", &[period(20.0), field("Écart-type", 0.5, 5.0, 0.5, 2.0)], ONE, VALUE,
        |b, s| { let r = bollinger(&b.c, n(s, 0), s[1]);
                 one(ratio(&sub(&b.close(), &r.lower), &sub(&r.upper, &r.lower), 1.0)) }).pane().levels(&[0.0, 1.0]),
    def("BOLLWIDTH", "Largeur des bandes de Bollinger (%)", "Largeur Bollinger",
        &[period(20.0), field("Écart-type", 0.5, 5.0, 0.5, 2.0)], ONE, VALUE,
        |b, s| { let r = bollinger(&b.c, n(s, 0), s[1]);
                 one(ratio(&sub(&r.upper, &r.lower), &r.middle, 100.0)) }).pane().search("bollinger bands width"),
    def("BBTREND", "BBTrend", "BBTrend", &[length("Courte", 20.0), length("Longue", 50.0), factor(2.0)], BARS, HISTOGRAM,
        |b, s| { let (short, long) = (bollinger(&b.c, n(s, 0), s[2]), bollinger(&b.c, n(s, 1), s[2]));
                 let low = map(&sub(&short.lower, &long.lower), f64::abs);
                 let high = map(&sub(&short.upper, &long.upper), f64::abs);
                 one(ratio(&sub(&low, &high), &short.middle, 100.0)) }).pane(),
    def("HV", "Volatilité historique (%)", "Volatilité", &[period(10.0)], ONE, VALUE,
        |b, s| one(study::historical_volatility(b, n(s, 0)))).pane().search("historical volatility"),
    def("RVI", "Relative Volatility Index", "RVI", &[period(10.0), length("Lissage", 14.0)], ONE, VALUE,
        |b, s| one(study::relative_volatility(b, n(s, 0), n(s, 1)))).pane().levels(&[20.0, 80.0]),
    def("STDEV", "Écart-type", "Écart-type", &[period(20.0)], ONE, VALUE,
        |b, s| one(stdev(&b.close(), n(s, 0)))).pane().search("standard deviation"),
    def("STDERR", "Erreur standard", "Erreur std", &[period(21.0)], ONE, VALUE,
        |b, s| one(study::standard_error(b, n(s, 0)))).pane().search("standard error"),
    def("SLOPE", "Pente de régression linéaire", "Pente", &[period(14.0)], BARS, HISTOGRAM,
        |b, s| one(window(&b.close(), n(s, 0), |v| regression(v).0))).pane().precise().search("linear regression slope"),
    def("ULCER", "Ulcer Index", "Ulcer", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::ulcer(b, n(s, 0)))).pane(),

    // Volume
    def("VOLMA", "Volume et sa moyenne mobile", "Volume MM", &[period(20.0)], ONE,
        &[bars("histogram", Some("Volume")), line("value", 0, "")],
        |b, s| vec![b.volume(), sma(&b.volume(), n(s, 0))]).pane().whole(),
    def("RVOL", "Volume relatif", "Volume relatif", &[period(20.0)], ONE, VALUE,
        |b, s| one(ratio(&b.volume(), &sma(&lag(&b.volume(), 1), n(s, 0)), 1.0))).pane().levels(&[1.0]).search("relative volume"),
    def("OBV", "On Balance Volume (OBV)", "OBV", &[], ONE, VALUE,
        |b, _| one(study::on_balance_volume(b))).pane().whole(),
    def("AD", "Accumulation/Répartition", "Accum./Répart.", &[], ONE, VALUE,
        |b, _| one(study::accumulation(b))).pane().whole().search("accumulation distribution"),
    def("CMF", "Chaikin Money Flow", "CMF", &[period(20.0)], ONE, VALUE,
        |b, s| one(study::chaikin_money_flow(b, n(s, 0)))).pane().levels(&[0.0]),
    def("CHAIKINOSC", "Chaikin Oscillator", "Chaikin Osc.", &[length("Rapide", 3.0), length("Lente", 10.0)], ONE, VALUE,
        |b, s| one(study::chaikin_oscillator(b, n(s, 0), n(s, 1)))).pane().levels(&[0.0]).whole(),
    def("MFI", "Money Flow Index", "MFI", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::money_flow_index(b, n(s, 0)))).pane().levels(&[20.0, 80.0]).whole(),
    def("PVT", "Price Volume Trend", "PVT", &[], ONE, VALUE,
        |b, _| one(study::price_volume_trend(b))).pane().whole(),
    def("NETVOL", "Volume net", "Volume net", &[], BARS, HISTOGRAM,
        |b, _| one(study::net_volume(b))).pane().whole().search("net volume"),
    def("EFI", "Elder's Force Index", "Force Index", &[period(13.0)], ONE, VALUE,
        |b, s| one(study::force_index(b, n(s, 0)))).pane().levels(&[0.0]).whole().search("elder force"),
    def("EOM", "Ease of Movement", "EOM", &[period(14.0)], ONE, VALUE,
        |b, s| one(study::ease_of_movement(b, n(s, 0)))).pane().levels(&[0.0]).precise().search("facilité de mouvement"),
    def("KLINGER", "Klinger Oscillator", "Klinger", &[], SIGNAL, WITH_SIGNAL,
        |b, _| study::klinger(b)).pane().whole(),
    def("VOLOSC", "Oscillateur de volume", "Osc. de volume", &[length("Courte", 5.0), length("Longue", 10.0)], ONE, VALUE,
        |b, s| { let long = ema(&b.volume(), n(s, 1));
                 one(ratio(&sub(&ema(&b.volume(), n(s, 0)), &long), &long, 100.0)) }).pane().levels(&[0.0]).search("volume oscillator"),
    def("PVO", "Percentage Volume Oscillator", "PVO",
        &[length("Moyenne rapide", 12.0), length("Moyenne lente", 26.0), length("Signal", 9.0)], SIGNAL, OSCILLATOR,
        |b, s| study::price_oscillator(&b.volume(), n(s, 0), n(s, 1), n(s, 2))).pane(),
    def("NVI", "Negative Volume Index", "NVI", &[length("Signal", 255.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::volume_index(b, true, n(s, 0))).pane(),
    def("PVI", "Positive Volume Index", "PVI", &[length("Signal", 255.0)], SIGNAL, WITH_SIGNAL,
        |b, s| study::volume_index(b, false, n(s, 0))).pane(),
    def("BWMFI", "Market Facilitation Index (Bill Williams)", "BW MFI", &[], BARS, HISTOGRAM,
        |b, _| one(ratio(&sub(&b.high(), &b.low()), &b.volume(), 1_000_000.0))).pane().precise(),
];

pub fn find(kind: &str) -> Option<&'static Definition> {
    CATALOG.iter().find(|definition| definition.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wavy series that rises, with some volume.
    fn sample(length: usize) -> Bars {
        let mut bars = Bars::default();
        for i in 0..length {
            let x = i as f64;
            let close = 100.0 + x * 0.05 + (x / 7.0).sin() * 6.0 + (x / 3.0).cos() * 2.0;
            let open = close - (x / 5.0).sin();
            bars.t.push(1_700_000_000 + i as i64 * 86_400);
            bars.o.push(open);
            bars.c.push(close);
            bars.h.push(open.max(close) + 1.0 + (x / 4.0).sin().abs());
            bars.l.push(open.min(close) - 1.0 - (x / 6.0).cos().abs());
            bars.v.push(10_000.0 + ((x / 2.0).sin() * 5_000.0).round());
        }
        bars
    }

    fn defaults(definition: &Definition) -> Vec<f64> {
        definition.fields.iter().map(|f| f.default).collect()
    }

    fn run(kind: &str, bars: &Bars) -> Vec<Line> {
        let definition = find(kind).unwrap();
        (definition.compute)(bars, &defaults(definition))
    }

    #[test]
    fn the_catalogue_is_consistent() {
        let bars = sample(600);
        let mut kinds = std::collections::BTreeSet::new();
        for definition in CATALOG {
            let kind = definition.kind;
            assert!(kinds.insert(kind), "{kind} is listed twice");
            for field in definition.fields {
                assert!(
                    (field.min..=field.max).contains(&field.default),
                    "{kind}: default of {}",
                    field.label
                );
            }
            let lines = (definition.compute)(&bars, &defaults(definition));
            assert_eq!(lines.len(), definition.series.len(), "{kind}");
            let mut names = std::collections::BTreeSet::new();
            for (series, line) in definition.series.iter().zip(&lines) {
                assert!(names.insert(series.name), "{kind}: {}", series.name);
                assert!(
                    series.style == Style::Histogram || series.slot < definition.colours.len(),
                    "{kind}: colour of {}",
                    series.name
                );
                assert!(line.len() >= bars.len(), "{kind}: {}", series.name);
                assert!(
                    line.iter().flatten().all(|value| value.is_finite()),
                    "{kind}"
                );
                assert!(
                    line.iter().any(Option::is_some),
                    "{kind}: {} stays empty",
                    series.name
                );
            }
        }
        assert!(CATALOG.len() > 100);
    }

    #[test]
    fn short_and_flat_series_do_not_break_anything() {
        let mut flat = sample(40);
        flat.o = vec![5.0; 40];
        flat.h = vec![5.0; 40];
        flat.l = vec![5.0; 40];
        flat.c = vec![5.0; 40];
        flat.v = vec![0.0; 40];
        for bars in [Bars::default(), sample(1), sample(2), sample(3), flat] {
            for definition in CATALOG {
                for line in (definition.compute)(&bars, &defaults(definition)) {
                    assert!(
                        line.iter().flatten().all(|value| value.is_finite()),
                        "{} on {} bars",
                        definition.kind,
                        bars.len()
                    );
                }
            }
        }
    }

    #[test]
    fn averages_agree_with_each_other() {
        let line = of(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(wma(&line, 3)[4], Some((3.0 + 8.0 + 15.0) / 6.0));
        // On a straight line, the least squares value is the last one.
        assert_eq!(study::least_squares(&line, 4)[4], Some(5.0));
        assert_eq!(sma(&line, 3), average(&[1.0, 2.0, 3.0, 4.0, 5.0], 3));
        assert_eq!(
            ema(&line, 3),
            super::super::ema(&[1.0, 2.0, 3.0, 4.0, 5.0], 3)
        );
    }

    #[test]
    fn shared_building_blocks_match_the_older_functions() {
        let bars = sample(100);
        let old = atr(&bars.h, &bars.l, &bars.c, 14);
        for (new, old) in bars.atr(14).iter().zip(&old) {
            match (new, old) {
                (Some(new), Some(old)) => assert!((new - old).abs() < 1e-9),
                (new, old) => assert_eq!(new, old),
            }
        }
    }

    #[test]
    fn volume_and_range_indicators() {
        let mut bars = Bars::default();
        for (i, (high, low, close, volume)) in [
            (11.0, 9.0, 10.0, 100.0),
            (12.0, 10.0, 12.0, 200.0),
            (12.0, 10.0, 10.0, 50.0),
        ]
        .into_iter()
        .enumerate()
        {
            bars.t.push(i as i64 * 86_400);
            bars.o.push(close);
            bars.h.push(high);
            bars.l.push(low);
            bars.c.push(close);
            bars.v.push(volume);
        }
        assert_eq!(
            study::on_balance_volume(&bars),
            vec![Some(0.0), Some(200.0), Some(150.0)]
        );
        // Closes at the middle, the top, then the bottom of the range.
        assert_eq!(
            study::accumulation(&bars),
            vec![Some(0.0), Some(200.0), Some(150.0)]
        );
        assert_eq!(study::williams_r(&bars, 3)[2], Some(-200.0 / 3.0));
    }

    #[test]
    fn indicators_drawn_ahead_are_longer_than_the_prices() {
        let bars = sample(120);
        let cloud = run("ICHIMOKU", &bars);
        assert_eq!(cloud[0].len(), 120);
        assert_eq!(cloud[3].len(), 145);
        assert!(cloud[3][144].is_some());
        assert_eq!(run("ALLIGATOR", &bars)[0].len(), 128);
    }

    #[test]
    fn stops_switch_sides() {
        let bars = sample(200);
        for kind in ["SUPERTREND", "VSTOP"] {
            let lines = run(kind, &bars);
            for i in 30..200 {
                assert_ne!(lines[0][i].is_some(), lines[1][i].is_some(), "{kind} {i}");
            }
            assert!(lines[0].iter().any(Option::is_some), "{kind}");
            assert!(lines[1].iter().any(Option::is_some), "{kind}");
        }
    }

    #[test]
    fn zig_zag_turns_at_the_extremes() {
        let prices = [10.0, 11.0, 12.0, 10.0, 8.0, 9.0, 11.0];
        let mut bars = Bars::default();
        for (i, price) in prices.into_iter().enumerate() {
            bars.t.push(i as i64);
            for list in [&mut bars.o, &mut bars.h, &mut bars.l, &mut bars.c] {
                list.push(price);
            }
            bars.v.push(1.0);
        }
        assert_eq!(
            study::zig_zag(&bars, 10.0),
            vec![
                Some(10.0),
                None,
                Some(12.0),
                None,
                Some(8.0),
                None,
                Some(11.0)
            ]
        );
    }
}
