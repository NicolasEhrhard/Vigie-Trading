// Le cœur simulé de l'essai de l'étape 12, repris de celui de la maquette : il répond à la place de Rust, avec des chiffres inventés.
import MARGE from "./marge-exemple.json";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

// Le lundi 21 décembre 2026 à 16:20, heure de Paris : l'essai montre toujours le même instant.
export const NOW = Date.UTC(2026, 11, 21, 15, 20) / 1000;
const JOUR = 86400, TODAY = "2026-12-21";
const iso = (t) => new Date(t * 1000).toISOString().slice(0, 10);
const hasard = (g) => () => (g = (g * 16807) % 2147483647) / 2147483647;

/* isin, nom, genre, compte, place, quantité, prix de revient, cours, veille, graine, éligible PEA */
const T = {
  world: ["FR0011869353", "Amundi MSCI World Swap (PEA)", "ETF", "PEA", "Euronext Paris", 310, 27.4, 34.86, 34.71, 71, true],
  air: ["NL0000235190", "Airbus", "STOCK", "PEA", "Euronext Paris", 22, 141.3, 186.72, 188.4, 12, true],
  ai: ["FR0000120073", "Air Liquide", "STOCK", "PEA", "Euronext Paris", 18, 158.9, 176.2, 175.38, 58, true],
  su: ["FR0000121972", "Schneider Electric", "STOCK", "PEA", "Euronext Paris", 9, 201.5, 243.65, 240.9, 91, true],
  sp: ["IE00B5BMR087", "iShares Core S&P 500", "ETF", "CTO", "Xetra", 12, 540.2, 612.4, 610.1, 7],
  tsla: ["US88160R1014", "Tesla", "STOCK", "CTO", "Nasdaq", 9, 214.6, 338.1, 329.8, 41],
  asml: ["NL0010273215", "ASML", "STOCK", "CTO", "Euronext Amsterdam", 3, 688, 742.3, 748.9, 23, true],
  btc: ["XF000BTC0017", "Bitcoin", "CRYPTO", "CRYPTO", "Crypto", 0.082, 61200, 88450, 87210, 19],
  eth: ["XF000ETH0019", "Ethereum", "CRYPTO", "CRYPTO", "Crypto", 1.4, 2480, 3120, 3164, 27],
  sol: ["XF000SOL0010", "Solana", "CRYPTO", "CRYPTO", "Crypto", 11, 121, 148.3, 144.9, 63],
  nvda: ["US67066G1040", "NVIDIA", "STOCK", "WATCH", "Nasdaq", 0, 0, 158.42, 156.2, 37],
  mc: ["FR0000121014", "LVMH", "STOCK", "WATCH", "Euronext Paris", 0, 0, 604.8, 611.2, 83, true],
  iwda: ["IE00B4L5Y983", "iShares Core MSCI World", "ETF", "CTO", "Euronext Amsterdam", 30, 96.5, 110.8, 110.3, 21],
  tte: ["FR0000120271", "TotalEnergies", "STOCK", "CTO", "Euronext Paris", 42, 54.1, 58.34, 57.9, 33, true],
  // À levier : la quantité est en € par point, négative pour une vente ; puis stop, limite, taux de marge.
  fr40: ["IG.FR40", "France 40", "OTHER", "PEA", "Indice", 2, 8120, 8164.5, 8131, 12, false, 8040, 8290, 0.05],
  de40: ["IG.DE40", "Allemagne 40", "OTHER", "CTO", "Indice", -1, 24310, 24372, 24398, 55, false, 24560, 23900, 0.05],
  eurusd: ["IG.EURUSD", "EUR/USD", "OTHER", "PEA", "Change", 1, 11742, 11768, 11751, 29, false, 11640, 11900, 0.0333],
  or: ["IG.GOLD", "Or", "OTHER", "WATCH", "Matière première", 0, 0, 4092.6, 4078.1, 44, false],
};
const champs = ["isin", "nom", "genre", "compte", "place", "q", "pru", "cours", "veille", "graine", "pea", "stop", "limite", "marge"];
const TITRES = Object.fromEntries(Object.entries(T).map(([k, v]) => [k, Object.fromEntries(champs.map((c, i) => [c, v[i]]))]));
export const parIsin = Object.fromEntries(Object.values(TITRES).map((t) => [t.isin, t]));

export const COURTIERS = {
  tr: { nom: "Trade Republic", sigle: "TR", coul: "#c3cad5", types: ["comptant"], comptes: ["PEA", "CTO", "Crypto"], titres: ["world", "air", "ai", "su", "sp", "tsla", "asml", "btc", "eth", "nvda", "mc"] },
  xtb: { nom: "XTB", sigle: "XT", coul: "#9c2f8a", types: ["comptant"], comptes: ["CTO"], fichier: true, titres: ["iwda", "tte", "sp", "nvda"] },
  ig: { nom: "IG", sigle: "IG", coul: "#e4572e", types: ["levier"], comptes: ["Spread betting", "CFD"], fonds: 10000, titres: ["fr40", "eurusd", "de40", "or"] },
  bb: { nom: "Boursobank", sigle: "BO", coul: "#2f6fd0", exemple: true, types: ["comptant"], comptes: ["PEA"], fichier: true, titres: ["ai", "air"] },
  ib: { nom: "Interactive Brokers", sigle: "IB", coul: "#1f7a8c", exemple: true, types: ["comptant"], comptes: ["CTO"], titres: ["tsla", "sp"] },
  kr: { nom: "Kraken", sigle: "KR", coul: "#7757e8", exemple: true, types: ["crypto"], comptes: ["Crypto"], titres: ["btc", "eth", "sol"] },
  dg: { nom: "DEGIRO", sigle: "DE", coul: "#4c7f9e", exemple: true, types: ["comptant"], comptes: ["CTO"], fichier: true, titres: ["sp", "tte"] },
  et: { nom: "eToro", sigle: "ET", coul: "#5f8f3e", exemple: true, types: ["comptant"], comptes: ["CTO"], titres: ["tsla"] },
};
export const courant = { id: "tr", deconnecte: false, vide: false };
const C = () => COURTIERS[courant.id];
export const levier = () => C().types[0] === "levier";
export const lignes = (id = courant.id, scope = "ALL") => COURTIERS[id].titres.map((k) => TITRES[k]).filter((t) => t.compte !== "WATCH" && (scope === "ALL" || t.compte === scope));

/** Les chiffres d'un courtier, seul : rien ne s'additionne entre deux courtiers. */
export function chiffres(id = courant.id, scope = "ALL") {
  const l = lignes(id, scope), s = (f) => l.reduce((a, t) => a + f(t), 0);
  const jour = s((t) => t.q * (t.cours - t.veille)), gain = s((t) => t.q * (t.cours - t.pru));
  if (COURTIERS[id].types[0] !== "levier") { const total = s((t) => t.q * t.cours); return { total, jour, gain, investi: total - gain }; }
  const expo = s((t) => Math.abs(t.q) * t.cours), marge = s((t) => Math.abs(t.q) * t.cours * t.marge), total = COURTIERS[id].fonds + gain;
  return { total, jour, gain, investi: COURTIERS[id].fonds, expo, marge, dispo: total - marge, levier: expo / total, part: (marge / total) * 100 };
}

/* ---- Les bougies ---- */
const memoire = new Map();
function jours(t) {
  if (memoire.has(t.isin)) return memoire.get(t.isin);
  const r = hasard(t.graine * 7919), lev = t.isin.startsWith("IG."), amp = lev ? 0.007 : t.genre === "CRYPTO" ? 0.026 : t.genre === "ETF" ? 0.009 : 0.016;
  const dates = []; for (let d = NOW - 760 * JOUR; d <= NOW; d += JOUR) { const j = new Date(d * 1000).getUTCDay(); if (t.genre === "CRYPTO" || (j && j < 6)) dates.push(Date.parse(iso(d) + "T08:00:00Z") / 1000); }
  const n = dates.length, c = [1]; let elan = 0;
  for (let i = 1; i < n; i++) { elan = elan * 0.9 + (r() - 0.5) * amp * 0.35; c.push(c[i - 1] * (1 + (r() - 0.485) * amp * 1.5 + elan)); }
  const k = t.veille / c[n - 2]; const b = [];
  for (let i = 0; i < n; i++) {
    const cl = i === n - 1 ? t.cours : c[i] * k, pr = i ? c[i - 1] * k : cl, op = pr * (1 + (r() - 0.5) * amp * 0.5), m = cl * amp * 0.55;
    b.push({ t: dates[i], o: op, c: cl, h: Math.max(op, cl) + r() * m, l: Math.min(op, cl) - r() * m, v: Math.round((0.5 + r() + Math.abs(cl / pr - 1) * 30) * 900000) });
  }
  memoire.set(t.isin, b); return b;
}
function grouper(b, cle) { const out = []; let k0; for (const x of b) { const k = cle(x.t); if (k !== k0) { out.push({ ...x }); k0 = k; } else { const y = out[out.length - 1]; y.h = Math.max(y.h, x.h); y.l = Math.min(y.l, x.l); y.c = x.c; y.v += x.v; } } return out; }
function bougies(t, unit) {
  const d = jours(t);
  if (unit === "1d") return d;
  if (unit === "1w") return grouper(d, (x) => Math.floor((x / JOUR + 3) / 7));
  if (unit === "1mo") return grouper(d, (x) => iso(x).slice(0, 7));
  const pas = { "1m": 60, "5m": 300, "15m": 900, "1h": 3600 }[unit], r = hasard(t.graine * 104729 + pas), temps = [];
  for (let x = NOW - (NOW % pas); temps.length < 420; x -= pas) { const D = new Date(x * 1000), j = D.getUTCDay(), h = D.getUTCHours() + D.getUTCMinutes() / 60; if (t.genre === "CRYPTO" || (j && j < 6 && h >= 8 && h < 16.5)) temps.unshift(x); }
  const amp = 0.012 * Math.sqrt(pas / 28800), c = [1]; for (let i = 1; i < temps.length; i++) c.push(c[i - 1] * (1 + (r() - 0.49) * amp * 1.7));
  const k = t.cours / c[c.length - 1];
  return temps.map((x, i) => { const cl = c[i] * k, o = i ? c[i - 1] * k : cl, m = cl * amp * 0.5; return { t: x, o, c: cl, h: Math.max(o, cl) + r() * m, l: Math.min(o, cl) - r() * m, v: Math.round((0.4 + r()) * 30000) }; });
}
const moyenne = (v, p) => v.map((_, i) => (i < p - 1 ? null : v.slice(i - p + 1, i + 1).reduce((a, x) => a + x, 0) / p));
const expo = (v, p) => { let e = null; return v.map((x, i) => (i < p - 1 ? null : (e = e === null ? v.slice(0, p).reduce((a, y) => a + y, 0) / p : e + (x - e) * 2 / (p + 1)))); };
function rsi(v, p) { let g = 0, d = 0; return v.map((x, i) => { if (!i) return null; const e = x - v[i - 1], u = Math.max(e, 0), w = Math.max(-e, 0); if (i <= p) { g += u / p; d += w / p; } else { g = (g * (p - 1) + u) / p; d = (d * (p - 1) + w) / p; } return i < p ? null : 100 - 100 / (1 + g / (d || 1e-9)); }); }
const def = (kind, name, short, search, fields, colours, series, pane = false, levels = [], decimals = 2) => ({ kind, name, short, search, fields, colours, series, pane, levels, decimals });
const periode = (d) => [{ label: "Période", min: 1, max: 500, step: 1, default: d }], une = [{ name: "value", slot: 0, style: "line", legend: "" }];
const CATALOGUE = [
  def("SMA", "Moyenne mobile", "MM", "sma simple moving average", periode(20), [{ label: "Courbe", fallback: "--mm1" }], une),
  def("EMA", "Moyenne mobile exponentielle", "MME", "ema exponential", periode(20), [{ label: "Courbe", fallback: "--mm1" }], une),
  def("BOLL", "Bandes de Bollinger", "Bollinger", "", [...periode(20), { label: "Écart-type", min: 0.5, max: 5, step: 0.5, default: 2 }], [{ label: "Bandes", fallback: "--texte-3" }], [{ name: "upper", slot: 0, style: "line", legend: "haut" }, { name: "middle", slot: 0, style: "line", legend: null }, { name: "lower", slot: 0, style: "line", legend: "bas" }]),
  def("RSI", "RSI (indice de force relative)", "RSI", "relative strength index", periode(14), [{ label: "Courbe", fallback: "--mm2" }], une, true, [30, 70]),
];
function calculer(s, b) {
  const v = b.map((x) => x.c), p = s.period ?? 20;
  if (s.kind === "RSI") return [{ name: "value", values: rsi(v, p) }];
  if (s.kind === "EMA") return [{ name: "value", values: expo(v, p) }];
  if (s.kind === "BOLL") { const m = moyenne(v, p), e = m.map((x, i) => (x === null ? null : Math.sqrt(v.slice(i - p + 1, i + 1).reduce((a, y) => a + (y - x) ** 2, 0) / p) * (s.params?.[0] ?? 2))); return [{ name: "upper", values: m.map((x, i) => (x === null ? null : x + e[i])) }, { name: "middle", values: m }, { name: "lower", values: m.map((x, i) => (x === null ? null : x - e[i])) }]; }
  return [{ name: "value", values: moyenne(v, p) }];
}
/** Les achats, posés sur de vraies bougies : leur moyenne donne le prix de revient. */
function achats(t) {
  if (!t.q) return [];
  const b = jours(t), n = b.length, q = Math.abs(t.q);
  if (t.isin.startsWith("IG.")) return [{ t: b[n - 6].t + 7200, side: t.q > 0 ? "BUY" : "SELL", qty: q, amount: q * t.pru }];
  return [[n - 148, 0.5], [n - 66, 0.3], [n - 24, 0.2]].map(([i, part]) => ({ t: b[i].t + 7200, side: "BUY", qty: +(q * part).toFixed(4), amount: q * part * b[i].c }));
}

/* ---- La journée : de 9 h à 16 h 20, toutes les dix minutes ---- */
function courbeJour(id = courant.id) {
  const gain = chiffres(id).jour, r = hasard(id.charCodeAt(0) * 977 + id.charCodeAt(1)), pts = [], n = 44, a = Math.abs(gain) * 0.55 + 12; let x = 0;
  const brut = [0]; for (let i = 1; i <= n; i++) brut.push((x += (r() - 0.5) * a * 0.42));
  for (let i = 0; i <= n; i++) pts.push({ t: NOW - (n - i) * 600, gain: brut[i] - (brut[n] * i) / n + gain * (i / n) ** 0.8 });
  return pts;
}
function etincelle(t) { const r = hasard(t.graine * 31), n = 40, e = Math.abs(t.cours - t.veille) * 0.6 + t.cours * 0.0008, br = [0]; for (let i = 1; i <= n; i++) br.push(br[i - 1] + (r() - 0.5) * e * 0.5); return br.map((x, i) => t.veille + (t.cours - t.veille) * (i / n) + x - (br[n] * i) / n); }

function courbeValeur(scope) {
  const l = lignes(courant.id, scope); if (!l.length) return [];
  const { total, gain, investi } = chiffres(courant.id, scope);
  if (levier()) { const r = hasard(4243), n = 250, d = jours(l[0]).slice(-n), v = [0]; for (let i = 1; i < n; i++) v.push(v[i - 1] + (r() - 0.49) * 130); return d.map((x, i) => ({ day: iso(x.t), value: Math.round((investi * 0.94 + v[i] + ((total - investi * 0.94 - v[n - 1]) * i) / (n - 1)) * 100) / 100 })); }
  const ref = jours(l[0]).slice(-380).map((x) => iso(x.t)).filter((d) => { const j = new Date(d).getUTCDay(); return j && j < 6; });
  const cartes = l.map((t) => new Map(jours(t).map((x) => [iso(x.t), x.c])));
  return ref.map((day, i) => { const u = i / (ref.length - 1), plein = l.reduce((a, t, k) => a + t.q * (cartes[k].get(day) ?? t.cours), 0), part = 0.45 + 0.55 * Math.min(1, u * 1.25); return { day, value: day === TODAY ? total : plein * part }; });
}
function resume(scope) {
  const c = chiffres(courant.id, scope), l = lignes(courant.id, scope), pc = (g, b) => (b ? (g / b) * 100 : 0), g0 = c.gain;
  const j0 = courant.deconnecte ? 0 : c.jour, per = [["Aujourd'hui", j0], ["Cette semaine", j0], ["Ce mois-ci", g0 * 0.13 + c.jour], ["Cette année", g0 * 0.62], ["Depuis le début", g0]];
  return {
    total: c.total, totalIsClose: courant.deconnecte, today: courant.deconnecte ? { gain: 0, pct: 0 } : { gain: c.jour, pct: pc(c.jour, c.total - c.jour) },
    todayLines: courant.deconnecte ? [] : l.map((t) => { const g = t.q * (t.cours - t.veille); return { isin: t.isin, name: t.nom, account: t.compte, gain: g, pct: pc(g, Math.abs(t.q) * t.veille), dayChangePct: pc(t.cours - t.veille, t.veille) }; }).sort((a, b) => b.gain - a.gain),
    periods: per.map(([label, gain]) => ({ label, gain, pct: pc(gain, label === "Depuis le début" ? c.investi : c.total - gain) })),
    curve: courbeValeur(scope),
    positions: l.map((t) => ({ isin: t.isin, name: t.nom, qty: Math.abs(t.q), value: Math.abs(t.q) * t.cours, gainPct: pc(Math.sign(t.q) * (t.cours - t.pru), t.pru) })),
  };
}
const position = (t) => { const q = t.q, trades = achats(t); return q ? { account: t.compte, qty: Math.abs(q), pru: t.pru, value: Math.abs(q) * t.cours, gain: q * (t.cours - t.pru), gainPct: Math.sign(q) * (t.cours / t.pru - 1) * 100, gainToday: q * (t.cours - t.veille), dividends: t.genre === "STOCK" ? q * t.cours * 0.012 : 0, trades: trades.map((x) => ({ ts: x.t, side: x.side, qty: x.qty, amount: x.amount })) } : null; };
const change = (t) => (t.cours / t.veille - 1) * 100;
const fiche = (t) => { const s = { source: "YAHOO", symbol: t.isin }; const dans = lignes().find((x) => x.isin === t.isin); return { isin: t.isin, name: t.nom, kind: t.genre, peaEligible: !!t.pea, heldIn: dans?.compte, watched: !dans, price: t.cours, dayChangePct: change(t), sources: [{ ...s, label: levier() ? "IG" : t.place, rank: 0 }], chosen: s, sheetRead: true }; };

/* ---- Bilan, Projection, Actualités, Fiscalité : de quoi ouvrir les vraies pages ---- */
function bilan(scope, year) {
  const r = resume(scope), l = lignes(courant.id, scope), c = chiffres(courant.id, scope), cv = r.curve;
  const parts = (f) => { const m = new Map(); for (const t of l) m.set(f(t), (m.get(f(t)) ?? 0) + Math.abs(t.q) * t.cours); const s = [...m.values()].reduce((a, x) => a + x, 0); return [...m].map(([label, value]) => ({ label, value, pct: (value / s) * 100 })).sort((a, b) => b.value - a.value); };
  const jrs = cv.slice(1).map((p, i) => ({ day: p.day, gain: (p.value - cv[i].value) * 0.8, pct: (p.value / cv[i].value - 1) * 80 })).filter((d) => d.day.startsWith(String(year)));
  const mois = Array.from({ length: 12 }, (_, i) => { const d = jrs.filter((x) => +x.day.slice(5, 7) === i + 1); const g = d.reduce((a, x) => a + x.gain, 0); return { month: i + 1, gain: g, pct: (g / c.total) * 100 }; }).filter((m) => m.gain);
  const cout = { orders: 14, fundFees: 21.4, unknownFunds: 0, withheld: 12.3, total: 47.7 };
  return { expectedDividends: { total: 186, months: Array.from({ length: 12 }, (_, i) => ({ month: ((11 + i) % 12) + 1, amount: [0, 0, 18, 0, 62, 41, 0, 0, 22, 0, 43, 0][i] })) },
    total: c.total, totalIsClose: r.totalIsClose, today: r.today, periods: r.periods, irr: 11.4, curve: cv.map((p, i) => ({ ...p, invested: c.investi * (0.45 + 0.55 * Math.min(1, (i / cv.length) * 1.25)) })), years: [2025, 2026], days: jrs, months: mois,
    allocation: { account: parts((t) => (t.compte === "CRYPTO" ? "Crypto" : t.compte)), kind: parts((t) => ({ ETF: "ETF et fonds", STOCK: "Actions", CRYPTO: "Crypto-monnaies" })[t.genre] ?? "Autres"), sector: parts((t) => ({ ETF: "ETF (sans détail)", CRYPTO: "Crypto-monnaies" })[t.genre] ?? "Industrie"), country: parts((t) => ({ FR: "France", NL: "Pays-Bas", US: "États-Unis" })[t.isin.slice(0, 2)] ?? "Monde") },
    countriesEstimated: [], costs: { year: cout, all: { ...cout, orders: 31, total: 88.2 }, sharePct: 0.2, yearlyFundFees: 24 },
    positions: l.map((t) => ({ isin: t.isin, name: t.nom, account: t.compte, qty: t.q, pru: t.pru, price: t.cours, value: t.q * t.cours, weightPct: (t.q * t.cours / c.total) * 100, latent: t.q * (t.cours - t.pru), latentPct: (t.cours / t.pru - 1) * 100, dividends: 0, yearGain: t.q * (t.cours - t.pru) * 0.6 })) };
}
function projeter(v, plan, retraits) {
  const m = Math.pow(1 + plan.rate / 100, 1 / 12) - 1, years = []; let net = v, exhausted;
  for (let year = 2027; year <= plan.horizon; year++) { const y = { year, months: 12, start: v, paid: 0, withdrawn: 0, gains: 0 }; for (let k = 0; k < 12; k++) { const g = v * m; v += g; y.gains += g; const p = year <= plan.payUntil ? plan.monthly : 0; v += p; y.paid += p; let w = 0; if (retraits && year >= plan.withdrawFrom && plan.yearlyWithdrawal > 0) { w = Math.min(v, plan.yearlyWithdrawal / 12); v -= w; y.withdrawn += w; if (v <= 0.005) exhausted ??= year; } net += p - w; } years.push({ ...y, end: v, paidNet: net }); }
  return { rate: plan.rate, years, exhausted };
}
const PRESSE = ["Ce qui a fait bouger le cours aujourd'hui", "Les dates à retenir avant la fin de l'année", "Le point sur le dernier trimestre", "Le secteur résume son année en cinq chiffres"];
function actus() {
  return { enabled: true, refreshing: false, updatedAt: NOW - 300, followed: lignes().length, leftOut: 0,
    positions: lignes().flatMap((t, i) => [0, 1].map((k) => ({ isin: t.isin, name: t.nom, dayChangePct: change(t), ts: NOW - 2400 - i * 3100 - k * 72000, source: "Source fictive", title: `${t.nom} : ${PRESSE[(i + k) % 4].toLowerCase()}`, url: "" }))),
    market: ["Marchés", "Économie", "Banques centrales"].flatMap((theme, i) => [0, 1, 2].map((k) => ({ theme, ts: NOW - 1800 - i * 900 - k * 14000, source: "Source fictive", title: PRESSE[(i + k) % 4], url: "" }))) };
}
function impots(year) {
  const c = chiffres(), ctoL = lignes(courant.id, "CTO"), rates = { ir: 12.8, ps: 18.6 };
  const wi = ctoL.map((t) => { const latent = t.q * (t.cours - t.pru); return { name: t.nom, isin: t.isin, qty: t.q, value: t.q * t.cours, pmp: t.pru, latent, tax: Math.max(0, latent * 0.314) }; });
  return { years: [2025, 2026], currentYear: 2026, expiring: 0, rates, carry: [], cryptoSales: [],
    ctoSales: [{ day: "2026-06-11", name: "NVIDIA", isin: "US67066G1040", qty: 6, proceeds: 912, pmp: 118, cost: 708, gain: 204 }],
    income: [{ label: "Dividendes", gross: 118, withheld: 15, net: 103 }],
    summary: { ctoNet: 204, ctoSales: 912, cryptoNet: 0, cryptoGain: 0, cryptoProceeds: 0, cryptoSales: 0, cryptoExempt: true, dividendsGross: 118, interestGross: 0, withheld: 15, carryUsed: 0, base: 322, taxLeft: 86.1 },
    pea: { opened: "2023-03-14", fiveYears: "2028-03-14", beforeFiveYears: true, deposits: 14200, ceilingLeft: 135800, value: chiffres(courant.id, "PEA").total, gain: chiffres(courant.id, "PEA").gain, withdrawalTax: 0, planWouldClose: true, priorDeposits: 0, openDateSetting: null },
    peaCountdown: { years: 1, months: 2, days: 21 }, whatIf: { lines: wi, latent: wi.reduce((a, x) => a + x.latent, 0), tax: wi.reduce((a, x) => a + x.tax, 0) } };
}

/* ---- Les réponses ---- */
/** La situation de l'essai : les courtiers connectés, l'état de chacun, et les réponses retardées. */
export const essai = { liste: ["tr", "xtb", "ig"], etats: {}, comptesIg: 1, lent: {}, appels: [], panne: false, marge: "calme", banc: "" };
const memo = JSON.parse(sessionStorage.getItem("etape12") ?? '[["ui.evenements","1"],["ui.theme","dark"]]');
const reglages = new Map(memo);
const FAMILLE = { comptant: "CASH", levier: "LEVERAGED", crypto: "CASH" };
function carte(id) {
  const c = COURTIERS[id], e = essai.etats[id] ?? {}, lev = c.types[0] === "levier", date = e.date ?? NOW - 60, d = reglages.get("ui.discret") === "1";
  return { id, broker: id === "tr" ? "TRADE_REPUBLIC" : id.toUpperCase(), brokerName: c.nom, country: "FR", label: c.nom, environment: "LIVE", colour: c.coul,
    capabilities: { access: c.fichier ? "FILE_IMPORT" : lev ? "OFFICIAL_API" : "UNOFFICIAL", families: [FAMILLE[c.types[0]]], livePrices: id === "tr", taxDocument: false, watchlist: id === "tr" },
    lastSyncAt: date, dataAsOf: date, status: e.status ?? "UP_TO_DATE", action: e.action, failure: e.failure, wholeAt: e.wholeAt, accounts: c.comptes, value: d ? undefined : chiffres(id).total, valueIsClose: false, runningGain: lev && !d ? chiffres(id).gain : undefined };
}
const marges = { limites: {}, plan: {} };
/** `essai.marge` : calme, tendu, neuf (sans limite), court (sans historique), ecart, vide. */
function marge(n) {
  const cas = essai.marge, c = structuredClone(MARGE[cas === "tendu" ? "tendu" : "calme"]);
  Object.assign(c, { id: `ig:${n}`, label: `Compte ${n}` });
  if (cas === "neuf") c.limits.forEach((l) => { delete l.limit; l.standing = "UNSET"; });
  if (cas === "court") { for (const k of ["sessions", "worstDay", "chance"]) delete c.risk[k]; c.risk.sameBets = []; c.risk.positions.forEach((p) => { delete p.share; delete p.stopDays; }); }
  if (cas === "ecart") { delete c.risk; c.blocked = "GAINS"; c.limits.forEach((l) => { delete l.value; delete l.standing; }); }
  if (cas === "vide") { delete c.risk; c.positions = 0; c.margin = c.exposure = 0; c.available = c.capital; c.defence.forEach((l) => delete l.loss); c.limits.forEach((l) => { delete l.value; delete l.standing; }); }
  for (const l of c.limits) if (l.kind in marges.limites) { const v = marges.limites[l.kind]; if (v === null) delete l.limit; else l.limit = v; l.standing = v === null ? "UNSET" : (l.kind === "MOVEMENT" ? (l.value ?? 101) < v : (l.value ?? 0) > v) ? "OVER" : "KEPT"; }
  for (const l of c.defence) if (l.tier in marges.plan) l.text = marges.plan[l.tier];
  return c;
}
function compteLevier(n) {
  const c = chiffres("ig");
  return { id: `ig:${n}`, label: `Compte ${n}`, kind: n === 1 ? "SPREADBET" : "CFD", currency: n === 1 ? "EUR" : "USD", asOf: NOW - 60, capital: c.total, runningGain: c.gain, margin: c.marge, available: c.dispo, exposure: c.expo, leverage: c.levier, gainsAgree: true,
    positions: lignes("ig").map((t, i) => ({ dealId: `D${i}`, name: t.nom, epic: t.isin, side: t.q > 0 ? "BUY" : "SELL", size: Math.abs(t.q), openLevel: t.pru, price: t.cours, gain: t.q * (t.cours - t.pru), currency: "EUR", openedAt: NOW - 5 * JOUR, stopLevel: t.stop, limitLevel: t.limite, dayChange: change(t), closed: t.isin === "IG.EURUSD" ? true : undefined })) };
}
const attend = (id) => ["DISCONNECTED", "ACTION_NEEDED"].includes(essai.etats[id]?.status);
/** Le vrai cœur, sur des positions inventées : `banc_marge` dans `views/leverage_trial.rs`. */
const AU_BANC = ["leverage_margin", "leverage_workshop", "leverage_forecast", "leverage_moves", "leverage_lighten", "leverage_crisis_save", "leverage_limit_save", "leverage_defence_save", "leverage_search", "leverage_market_read"];
async function auBanc(command, args) {
  const reponse = await (await fetch("http://127.0.0.1:1430", { method: "POST", body: JSON.stringify({ base: essai.banc, command, args }) })).json();
  if (reponse.error !== undefined) throw reponse.error;
  return reponse.ok;
}
function repondre(nom, a) {
    if (essai.banc && AU_BANC.includes(nom)) return auBanc(nom, a);
    if (COURTIERS[a?.connection]) courant.id = a.connection;
    courant.deconnecte = attend(courant.id); courant.vide = !essai.liste.length;
    const t = a?.isin ? parIsin[a.isin] : undefined;
    switch (nom) {
      case "connections_list": return { connections: essai.liste.map(carte), marketLive: essai.liste.includes("tr") && !attend("tr"), toReview: 0, serviceFailing: essai.panne };
      case "brokers_day": return essai.liste.map((id) => { const c = chiffres(id), lev = COURTIERS[id].types[0] === "levier"; return { connection: id, gain: attend(id) ? undefined : c.jour, pct: attend(id) ? undefined : (c.jour / (c.total - c.jour)) * 100, curve: lev && !attend(id) ? courbeJour(id) : [] }; });
      case "leverage_view": return { accounts: Array.from({ length: essai.comptesIg }, (_, i) => compteLevier(i + 1)) };
      // Les réponses du vrai cœur sur des positions inventées (`ecrire_marge` dans `views/leverage_margin.rs`).
      case "leverage_margin": return { accounts: Array.from({ length: essai.comptesIg }, (_, i) => marge(i + 1)) };
      case "leverage_limit_save": marges.limites[a.kind] = a.value; return null;
      case "leverage_defence_save": marges.plan[a.tier] = a.text; return null;
      case "leverage_periods": return Array.from({ length: essai.comptesIg }, (_, i) => ({ accountId: `ig:${i + 1}`, week: { gain: 214.6, pct: 2.1 }, month: { gain: -86.4, pct: -0.8 } }));
      case "leverage_chart_data": { const x = parIsin[a.epic]; return { candles: bougies(x, a.unit), indicators: a.indicators.map((s) => ({ id: s.id, lines: calculer(s, bougies(x, a.unit)) })), trades: [], currency: "EUR", loadFailed: false }; }
      case "connection_logout": essai.etats[a.id] = { status: "DISCONNECTED", date: NOW - 3 * JOUR }; return null;
      // Une lecture demandée réussit après une seconde et demie ; une reconnexion demande le téléphone.
      case "connection_sync": setTimeout(() => { essai.etats[a.id] = { date: NOW, wholeAt: Math.floor(Date.now() / 1000) }; globalThis.relire(); }, 1500); return null;
      case "connection_reconnect": essai.etats[a.id] = { status: "CONNECTING", date: NOW - 3600 }; setTimeout(() => { essai.etats[a.id] = { status: "ACTION_NEEDED", action: "CONFIRMATION", date: NOW - 3600 }; globalThis.relire(); }, 1500); return null;
      case "import_remove": essai.liste = essai.liste.filter((id) => id !== "xtb"); return null;
      case "screener_get": return { companies: [], due: [] };
      case "auth_status": return { state: "connected" };
      case "settings_get": return reglages.get(a.key) ?? null;
      case "settings_set": reglages.set(a.key, a.value); sessionStorage.setItem("etape12", JSON.stringify([...reglages])); return null;
      case "app_version": return "0.14.0";
      case "indicator_catalog": return CATALOGUE;
      case "watchlist_get": return courant.vide ? [] : C().titres.map((k) => TITRES[k]).map((x) => ({ isin: x.isin, name: x.nom, group: x.compte, exchangeLabel: x.place, price: x.cours, dayChangePct: change(x) }));
      case "day_sparks": return Object.fromEntries(C().titres.map((k) => [TITRES[k].isin, etincelle(TITRES[k])]));
      case "day_curve": return courant.deconnecte ? [] : courbeJour(courant.id);
      case "portfolio_summary": return courant.vide ? { total: 0, totalIsClose: false, today: { gain: 0, pct: 0 }, todayLines: [], periods: [], curve: [], positions: [] } : resume(a.scope);
      case "instrument_get": case "chart_refresh_sources": return fiche(t);
      case "chart_data": { const b = bougies(t, a.unit), j = levier() || a.unit === "1d" || a.unit === "1w" || a.unit === "1mo"; return { candles: b, indicators: a.indicators.map((s) => ({ id: s.id, lines: calculer(s, b) })), trades: j ? achats(t) : [], pru: t.q ? t.pru : undefined, currency: "EUR", loadFailed: false }; }
      case "chart_events": return t.genre !== "STOCK" ? { earnings: [], dividends: [] } : { earnings: [["2026-04-29", "T1 2026", 1.42, 1.36, 2.1], ["2026-07-29", "T2 2026", 1.51, 1.55, -1.8], ["2026-10-28", "T3 2026", 1.63, 1.52, 3.2]].map(([day, period, eps, epsEstimate, reactionPct]) => ({ day, upcoming: false, period, eps, epsEstimate, epsSurprisePct: (eps / epsEstimate - 1) * 100, currency: "EUR", reactionPct })).concat([{ day: "2027-01-27", upcoming: true, period: "T4 2026", epsEstimate: 1.7, currency: "EUR" }]), dividends: t.isin === "US88160R1014" ? [] : [{ day: "2026-05-20", upcoming: false, amount: 1.9, currency: "EUR" }] };
      case "compare_data": { const x = parIsin[a.target] ?? TITRES.sp; return { source: "YAHOO", symbol: a.target, currency: "EUR", candles: bougies(x, a.unit) }; }
      case "position_detail": return position(t);
      case "search": { const q = a.query.toLowerCase(); return { limited: false, hits: Object.values(TITRES).filter((x) => x.isin.startsWith("IG.") === levier() && `${x.nom} ${x.isin}`.toLowerCase().includes(q)).map((x) => ({ isin: x.isin, name: x.nom, exchangeLabel: x.place, peaEligible: x.pea, price: x.cours, dayChangePct: change(x) })) }; }
      case "bilan_get": return bilan(a.scope, a.year);
      case "benchmark_curve": { const cv = courbeValeur(a.scope), m = new Map(jours(TITRES.iwda).map((x) => [iso(x.t), x.c])), b0 = m.get(cv[0].day); return { label: "MSCI World", points: cv.map((p) => ({ day: p.day, value: cv[0].value * ((m.get(p.day) ?? b0) / b0) * (p.value / cv[0].value) ** 0.6 })) }; }
      case "agenda": return [{ day: "2027-01-27", isin: "NL0000235190", name: "Airbus", kind: "EARNINGS" }, { day: "2027-02-19", isin: "FR0000120073", name: "Air Liquide", kind: "EARNINGS" }].filter((x) => lignes().some((y) => y.isin === x.isin));
      case "allocation_target": { const b = bilan(a.scope, 2026).allocation[a.axis]; return { comparison: { total: chiffres(courant.id, a.scope).total, coverage: 1, rows: b.map((x) => ({ ...x, outside: false })) } }; }
      case "exposure_get": return { issuerKeys: {}, valuedOn: TODAY, lines: [], inside: { capital: 0, issuers: [], sectors: [], issuerCoverage: 0, sectorCoverage: 0 }, sectorsChoices: [] };
      case "briefing_get": return { since: "2026-12-18", firstVisit: false, items: [], waiting: 0, coverage: [] };
      case "fees_projection": return { years: a.years, ratePct: a.ratePct, monthly: a.monthly, rows: [], without: 0, with: 0, cost: 0, coverage: { known: 0, funds: 0, knownValue: 0, fundsValue: 0 }, yearlyOrders: 0 };
      case "past_rates": return { portfolio: { rate: 6.8, from: "2024-11-21", to: TODAY, label: "Mon portefeuille" }, passive: [{ rate: 9.1, from: "2016-12-15", to: TODAY, label: "MSCI World, 10 ans" }] };
      case "projection_run": { const v = chiffres().total, main = projeter(v, a.plan, true); return { start: v, today: TODAY, main, withoutWithdrawals: projeter(v, a.plan, false), sustainable: (v * a.plan.rate) / 100, coveredFrom: main.years.find((y) => y.withdrawn > 0 && y.gains >= y.withdrawn)?.year }; }
      case "news_feed": return actus();
      case "news_list": return PRESSE.map((title, i) => ({ ts: NOW - 4000 - i * 50000, source: "Source fictive", title, url: "" }));
      case "why_moving": return { newsEnabled: true, news: [], events: [] };
      case "instrument_sheet": return { tags: [], keyFigures: [], events: [], history: [] };
      case "tax_year": return impots(a.year);
      case "tax_simulate": return { year: 2026, rates: { ir: 12.8, ps: 18.6 }, cto: lignes(courant.id, "CTO").map((x) => ({ isin: x.isin, name: x.nom, qty: x.q, price: x.cours })), crypto: [], peaValue: chiffres(courant.id, "PEA").total };
      case "ai_status": return { access: "subscription", ready: false, code: { installed: false, signedIn: false, paidKey: false }, hasKey: false, model: "", webSearch: false, consent: false, monthCostUsd: 0, monthRequests: 0 };
      case "alerts_list": { const l = [{ id: 1, isin: "NL0000235190", name: "Airbus", kind: "PRICE_BELOW", params: { price: 180 }, rearm: false, armed: true, createdAt: NOW - 9 * JOUR }]; return a.isin ? l.filter((x) => x.isin === a.isin) : l; }
      case "catalogue_list": return ["tr", "xtb", "ig"].map((id) => ({ code: id === "tr" ? "TRADE_REPUBLIC" : id.toUpperCase(), name: COURTIERS[id].nom, country: "FR", colour: COURTIERS[id].coul, capabilities: carte(id).capabilities, available: !essai.liste.includes(id) }));
      case "alert_log": case "errors_recent": case "ai_running": case "ai_analyses_list": return [];
      default: return null;
    }
}
export function installer() {
  mockWindows("main");
  mockIPC((nom, a) => {
    essai.appels.push({ nom, connection: a?.connection });
    const reponse = essai.avant ? essai.avant(nom, a, repondre) : repondre(nom, a), delai = essai.lent[a?.connection];
    return delai ? new Promise((fini) => setTimeout(() => fini(reponse), delai)) : reponse;
  }, { shouldMockEvents: true });
}
