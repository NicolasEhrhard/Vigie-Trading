// The Screener (maquettes/screener.html, C): the user says what counts, the companies are ordered
// by how close they are. The figures come from Yahoo, one exchange at a time, once a day.
import { errorText, screenerGet, screenerUpdate, type Screener, type ScreenerCompany, type ScreenerMarks } from "../api";
import { ilYa, nombre, signe } from "../format";
import { button, choix, dialogue, node } from "./outils";

const KEY = "vigie.screener";
/** Rows drawn at once: the list holds more than two thousand companies. */
const STEP = 50;
/** Failures in a row after which Yahoo is taken as out of reach. */
const GIVE_UP = 2;

type Criterion = keyof ScreenerMarks;
/** 0: no matter, 1: counts, 2: a must. */
type Weight = 0 | 1 | 2;
type Weights = Record<Criterion, Weight>;

const UNKNOWN = "non communiqué";
const un = (value: number) => nombre(Math.round(value * 10) / 10).replace(/,?0+$/, "");
const ans = (value: number) => `${un(value)} an${value >= 2 ? "s" : ""}`;
const percent = (value: number) => `${un(value)}\u00a0%`;
const change = (value: number | undefined) => (value === undefined ? UNKNOWN : `${signe(value)}${percent(Math.abs(value))}`);

// The figures, as a specialist writes them.
const marginText = ({ margin }: ScreenerCompany) => (margin === undefined ? UNKNOWN : `${margin < 0 ? "−" : ""}${percent(Math.abs(margin))}`);
const perText = ({ per, margin }: ScreenerCompany) =>
  per !== undefined ? un(per) : margin !== undefined && margin <= 0 ? "en perte" : UNKNOWN;
const dividendText = ({ dividend }: ScreenerCompany) =>
  dividend === undefined ? UNKNOWN : dividend > 0 ? percent(dividend) : "aucun";
/** Over a loss the ratio means nothing: it is not shown. */
function debtText({ debtYears, operatingLoss }: ScreenerCompany): string {
  if (debtYears === undefined) return UNKNOWN;
  if (operatingLoss) return "EBITDA négatif";
  return debtYears < 0 ? "trésorerie nette" : `${un(debtYears)}\u00a0×`;
}

/** The debts in plain words. */
function debtWords({ debtYears, operatingLoss }: ScreenerCompany): string {
  if (debtYears === undefined) return "";
  if (operatingLoss) return debtYears < 0 ? "Des dettes, et des pertes" : "Pas de dettes, mais des pertes";
  if (debtYears <= 0) return "Plus d'argent que de dettes";
  return debtYears < 1 ? "Moins d'un an d'EBITDA pour rembourser" : `${ans(debtYears)} d'EBITDA pour rembourser`;
}

const CRITERIA: {
  id: Criterion;
  title: string;
  /** The ratio behind the title, and what makes it strong. */
  term: string;
  strong: string;
  figure: (company: ScreenerCompany) => string;
  /** Said under the figure, when the mark also depends on it. */
  extra?: (company: ScreenerCompany) => string;
  /** What makes the mark, said in the tooltip of the heading. */
  rule: string;
}[] = [
  { id: "profit", title: "Rentable", term: "Marge nette", strong: "≥ 15 %", figure: marginText,
    rule: "Marge nette : ce qui reste sur 100 € de ventes. Fort : 15 % ou plus. Correct : 5 % ou plus." },
  { id: "growth", title: "En croissance", term: "Chiffre d'affaires, 1 an", strong: "≥ +8 %", figure: ({ growth }) => change(growth),
    rule: "Évolution du chiffre d'affaires sur un an. Fort : +8 % ou plus. Correct : en hausse." },
  { id: "solid", title: "Solide", term: "Dette nette / EBITDA", strong: "< 1", figure: debtText,
    rule: "Dette nette / EBITDA : années de bénéfice d'exploitation avant amortissements pour rembourser. Fort : moins de 1. Correct : 3 au plus. Les banques ne le publient pas." },
  { id: "price", title: "Bon prix", term: "PER (P/E)", strong: "≤ 14", figure: perText,
    rule: "PER, ou P/E : le cours divisé par le bénéfice par action des 12 derniers mois. Fort : 14 au plus. Correct : 22 au plus. Il varie beaucoup d'un secteur à l'autre." },
  { id: "dividend", title: "Dividende", term: "Rendement", strong: "≥ 3 %, 3 hausses", figure: dividendText,
    extra: ({ dividend, dividendYears }) => (dividend && dividendYears ? `${ans(dividendYears)} de hausse` : ""),
    rule: "Rendement : dividende annuel divisé par le cours. Fort : 3 % ou plus, en hausse depuis au moins 3 ans. Correct : 1 % ou plus." },
];

const PROFILES: { name: string; hint: string; weights: Weights }[] = [
  { name: "Solides et rentables", hint: "Gagnent bien, peu de dettes", weights: { profit: 2, growth: 1, solid: 2, price: 0, dividend: 0 } },
  { name: "En pleine croissance", hint: "Vendent toujours plus", weights: { profit: 1, growth: 2, solid: 1, price: 0, dividend: 0 } },
  { name: "Bons dividendes", hint: "Versent de l'argent régulièrement", weights: { profit: 1, growth: 0, solid: 1, price: 0, dividend: 2 } },
  { name: "Pas chères", hint: "Rentables et abordables", weights: { profit: 2, growth: 0, solid: 1, price: 2, dividend: 0 } },
  { name: "Équilibrées", hint: "Un peu de tout", weights: { profit: 1, growth: 1, solid: 1, price: 1, dividend: 1 } },
];

const PLACES = [["", "Partout"], ["FRANCE", "Cotées à Paris"], ["EURO", "Zone euro"], ["EUROPE", "Toute l'Europe"], ["US", "États-Unis"]] as const;
type Place = (typeof PLACES)[number][0];
const WEIGHTS = [["0", "Peu importe"], ["1", "Ça compte"], ["2", "Indispensable"]] as const;
const MARKS = ["Non communiqué", "Faible", "Correct", "Fort"];

interface Settings {
  weights: Weights;
  place: Place;
  sector: string;
}

/** What a damaged setting holds is dropped. */
function readSettings(): Settings {
  const settings: Settings = { weights: { ...PROFILES[0].weights }, place: "", sector: "" };
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Settings>;
    for (const { id } of CRITERIA) {
      const weight = saved.weights?.[id];
      if (weight === 0 || weight === 1 || weight === 2) settings.weights[id] = weight;
    }
    settings.place = PLACES.find(([key]) => key === saved.place)?.[0] ?? "";
    if (typeof saved.sector === "string") settings.sector = saved.sector;
  } catch {
    // The first profile then.
  }
  return settings;
}

function inPlace(company: ScreenerCompany, place: Place): boolean {
  if (!place) return true;
  if (place === "EURO") return company.zone === "FRANCE" || company.zone === "EURO";
  if (place === "EUROPE") return company.zone !== "US";
  return company.zone === place;
}

/** How close a company is to the choices, in %; `null` when a must is missing. */
function agreement(marks: ScreenerMarks, weights: Weights): number | null {
  let got = 0;
  let most = 0;
  for (const { id } of CRITERIA) {
    if (weights[id] === 2 && marks[id] < 2) return null;
    got += weights[id] * Math.max(0, marks[id] - 1);
    most += weights[id] * 2;
  }
  return most ? Math.round((100 * got) / most) : 0;
}

export function createScreenerView(actions: { sheet: (isin: string) => void; search: (name: string) => void }) {
  const root = document.querySelector<HTMLElement>("#screenerPage")!;
  const settings = readSettings();
  let view: Screener | null = null;
  let shown = STEP;
  let reading = false;
  /** Set once every exchange was asked, so that a failure does not ask again at each visit. */
  let failed: string[] = [];

  // The frame stays; only the state, the profiles and the rows are drawn again.
  const place = choix(PLACES, settings.place);
  place.id = "screenerLieu";
  place.setAttribute("aria-label", "Où sont-elles cotées ?");
  const sector = choix([["", "Tous les secteurs"]], "");
  sector.id = "screenerSecteur";
  sector.setAttribute("aria-label", "Secteur");
  const head = node("div", "scr-tete");
  head.append(node("h1", "", "Qu'est-ce qui compte pour toi ?"), place, sector);
  const status = node("p", "aide scr-etat");
  status.setAttribute("role", "status");
  const retry = button("Réessayer", () => void update());

  const profiles = node("div", "scr-profils");
  const profileButtons = PROFILES.map((profile) => {
    const choice = button("", () => {
      settings.weights = { ...profile.weights };
      changed();
    }, "");
    choice.append(node("b", "", profile.name), node("small", "", profile.hint));
    profiles.append(choice);
    return choice;
  });

  const table = node("table", "donnees");
  const thead = node("thead");
  const heading = node("tr");
  const count = node("th");
  heading.append(count);
  const weightLists = CRITERIA.map(({ id, title, term, strong, rule }) => {
    const cell = node("th");
    cell.title = rule;
    const list = choix(WEIGHTS, String(settings.weights[id]) as "0" | "1" | "2");
    list.setAttribute("aria-label", `${title} : ${term}`);
    list.addEventListener("change", () => {
      settings.weights[id] = Number(list.value) as Weight;
      changed();
    });
    cell.append(node("b", "", title), node("small", "", term), node("small", "scr-seuil", `fort : ${strong.replace(/ /g, "\u00a0")}`), list);
    heading.append(cell);
    return list;
  });
  const last = node("th", "", "Accord");
  last.title = "À quel point la société correspond à ce qui compte pour toi. À égalité, la plus grande d'abord.";
  heading.append(last);
  thead.append(heading);
  const rows = node("tbody");
  table.append(thead, rows);
  const scroll = node("div", "scr-defile");
  scroll.append(table);
  const empty = node("p", "discret scr-vide");
  const more = button("Afficher plus", () => {
    shown += STEP;
    render();
  });
  root.append(head, profiles, status, retry, scroll, empty, more);

  place.addEventListener("change", () => {
    settings.place = place.value as Place;
    changed();
  });
  sector.addEventListener("change", () => {
    settings.sector = sector.value;
    changed();
  });

  function changed(): void {
    localStorage.setItem(KEY, JSON.stringify(settings));
    shown = STEP;
    render();
  }

  function names(company: ScreenerCompany): HTMLElement {
    const box = node("div", "scr-nom", company.name);
    if (company.isin) box.append(" ", node("span", "badge", "J'en ai"));
    box.append(node("small", "", `${company.sector} · ${company.place}`));
    return box;
  }

  function row(company: ScreenerCompany, score: number): HTMLTableRowElement {
    const line = node("tr", "clic");
    const first = node("td");
    const open = button("", () => details(company), "scr-ouvrir");
    open.append(names(company));
    first.append(open);
    line.append(first);
    for (const { id, figure, extra } of CRITERIA) {
      const mark = company.marks[id];
      const cell = node("td", settings.weights[id] ? "" : "sans");
      const bars = node("span", `scr-note n${mark}`);
      bars.setAttribute("role", "img");
      bars.setAttribute("aria-label", MARKS[mark]);
      bars.append(node("i"), node("i"), node("i"));
      const value = figure(company);
      cell.append(bars, node("span", value === UNKNOWN ? "scr-chiffre tres-discret" : "scr-chiffre", value));
      const more = extra?.(company);
      if (more) cell.append(node("small", "", more));
      line.append(cell);
    }
    line.append(node("td", "num scr-accord", CRITERIA.some(({ id }) => settings.weights[id]) ? `${score} %` : "—"));
    // The button carries the keyboard; the rest of the line only the mouse.
    line.addEventListener("click", (event) => {
      if (!(event.target as Element).closest("button")) details(company);
    });
    return line;
  }

  /** The card of a company: the ratio and its figure, with their meaning in plain words. */
  function details(company: ScreenerCompany): void {
    const { marks, margin, per, growth, profitGrowth, dividend, dividendYears } = company;
    const trend = (value: number | undefined) => (value === undefined ? 0 : value > 0 ? 2 : 1);
    const lines: [string, string, string, number][] = [
      ["Marge nette", margin === undefined ? "" : margin > 0
        ? `Garde ${un(margin)} € sur 100 € de ventes` : `Perd ${un(-margin)} € pour 100 € de ventes`, marginText(company), marks.profit],
      ["Croissance du chiffre d'affaires", "Sur un an", change(growth), marks.growth],
      ["Croissance du bénéfice par action (BPA)", "Sur un an", change(profitGrowth), trend(profitGrowth)],
      ["Dette nette / EBITDA", debtWords(company), debtText(company), marks.solid],
      ["PER (P/E)", per === undefined ? "" : `L'action coûte ${ans(per)} de bénéfices`, perText(company), marks.price],
      ["Rendement du dividende", dividend ? `${un(dividend)} € par an pour 100 € d'actions` : "", dividendText(company), trend(dividend)],
      ["Hausses du dividende", "Années de suite", dividendYears === undefined ? UNKNOWN : dividendYears ? ans(dividendYears) : "aucune", trend(dividendYears)],
    ];
    const { isin } = company;
    const { body } = dialogue(company.name, (close) => [
      button("Fermer", close),
      isin
        ? button("Ouvrir sa fiche", () => { close(); actions.sheet(isin); }, "bouton principal")
        : button("Chercher ce titre", () => { close(); actions.search(company.name); }, "bouton principal"),
    ]);
    const list = node("ul", "scr-detail");
    for (const [term, words, value, mark] of lines) {
      const item = node("li");
      const sign = node("span", mark === 0 ? "tres-discret" : mark === 1 ? "baisse" : "hausse", mark === 0 ? "?" : mark === 1 ? "✕" : "✓");
      sign.setAttribute("aria-label", mark === 0 ? "Non communiqué" : mark === 1 ? "Point faible" : "Point fort ou correct");
      const label = node("span", "", term);
      if (words) label.append(node("small", "", words));
      item.append(sign, label, node("span", "", value.charAt(0).toUpperCase() + value.slice(1)));
      list.append(item);
    }
    body.append(node("p", "", `${company.sector} · ${company.place} · ${company.symbol}`), list,
      node("p", "aide", "Chiffres des 12 derniers mois publiés, d'après Yahoo Finance. Ce n'est pas un conseil."));
  }

  function render(): void {
    const { weights } = settings;
    profileButtons.forEach((choice, index) => {
      const same = CRITERIA.every(({ id }) => PROFILES[index].weights[id] === weights[id]);
      choice.setAttribute("aria-pressed", String(same));
    });
    CRITERIA.forEach(({ id }, index) => {
      weightLists[index].value = String(weights[id]);
      weightLists[index].classList.toggle("fort", weights[id] === 2);
    });
    const all = view?.companies ?? [];
    const sectors = [...new Set(all.map((company) => company.sector))].sort((a, b) => a.localeCompare(b, "fr"));
    if (all.length) {
      sector.replaceChildren(...choix([["", "Tous les secteurs"], ...sectors.map((name) => [name, name] as const)]).childNodes);
      sector.value = sectors.includes(settings.sector) ? settings.sector : "";
    }
    // The core gives the biggest first: the sort keeps that order between equals.
    const found = all
      .filter((company) => inPlace(company, settings.place) && (!sector.value || company.sector === sector.value))
      .flatMap((company) => {
        const score = agreement(company.marks, weights);
        return score === null ? [] : [{ company, score }];
      })
      .sort((a, b) => b.score - a.score);
    count.textContent = all.length
      ? `${nombre(found.length, 0)} société${found.length > 1 ? "s" : ""} sur ${nombre(all.length, 0)}, la plus proche de tes choix en premier`
      : "";
    rows.replaceChildren(...found.slice(0, shown).map(({ company, score }) => row(company, score)));
    scroll.hidden = !all.length;
    more.hidden = found.length <= shown;
    empty.hidden = !all.length || found.length > 0;
    empty.textContent = "Aucune société ne remplit tout ce qui est indispensable. Passe un critère à « Ça compte ».";
    retry.hidden = reading || !failed.length;
    if (!reading) {
      const parts = [];
      if (view?.asOf) parts.push(`Chiffres lus sur Yahoo Finance : ${ilYa(view.asOf, Date.now() / 1000).toLowerCase()}. Un classement selon tes choix, pas un conseil.`);
      if (failed.length) parts.push(`Pas de réponse pour : ${failed.join(", ")}.`);
      status.textContent = parts.join(" ");
    }
  }

  /** Reads the exchanges that are due, one at a time; the list grows as they come. */
  async function update(): Promise<void> {
    if (reading || !view) return;
    const { due } = view;
    if (!due.length) return;
    reading = true;
    failed = [];
    let inARow = 0;
    try {
      for (const [index, { code, label }] of due.entries()) {
        status.textContent = `Lecture des sociétés cotées à ${label}… (${index + 1} sur ${due.length})`;
        retry.hidden = true;
        try {
          await screenerUpdate(code);
          inARow = 0;
          // The first exchanges are the biggest: shown at once, then all together at the end.
          if (index < 3) {
            view = await screenerGet();
            render();
          }
        } catch (error) {
          console.error(error);
          failed.push(label);
          if (++inARow >= GIVE_UP) {
            failed = [...failed, ...due.slice(index + 1).map((other) => other.label)];
            break;
          }
        }
      }
      view = await screenerGet();
    } finally {
      reading = false;
      render();
    }
  }

  return {
    async refresh(): Promise<void> {
      if (reading) return;
      try {
        view = await screenerGet();
      } catch (error) {
        status.textContent = errorText(error);
        return;
      }
      render();
      // What failed is only asked again by the button.
      if (!failed.length) await update();
    },
  };
}
