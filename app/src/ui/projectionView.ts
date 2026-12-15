// The projection (PLAN-6 § 5.2, revised, maquettes/projection.html): five sentences to fill in,
// the answer in plain words, then the years. Hypotheses of the user, kept on this computer only.
import {
  errorText,
  pastRates,
  projectionRun,
  type PastRates,
  type Projection,
  type ProjectionPlan,
  type ProjectionRun,
  type ProjectionYear,
} from "../api";
import { estDiscret, MASQUE, montant, onDiscret, parisDay } from "../format";

const KEY = "vigie.projection";
const SVG = "http://www.w3.org/2000/svg";
const SCOPES: [string, string][] = [
  ["ALL", "tous mes comptes"],
  ["PEA,CTO", "PEA + CTO"],
  ["PEA", "mon PEA"],
  ["CTO", "mon CTO"],
  ["CRYPTO", "mes cryptos"],
];
export const PROJECTION_NOTE = "Projection sur tes hypothèses, pas une prévision.";

export interface ProjectionSettings extends ProjectionPlan {
  scope: string;
  withObjective: boolean;
}

const thisYear = () => Number(parisDay(Date.now() / 1000).slice(0, 4));

/** The hypotheses last typed; no rate is chosen for the user: 0 % until one is typed or taken. */
export function readProjection(): ProjectionSettings {
  const year = thisYear();
  const defaults: ProjectionSettings = {
    scope: "ALL",
    monthly: 0,
    payUntil: year + 10,
    yearlyWithdrawal: 0,
    withdrawFrom: year + 1,
    rate: 0,
    horizon: year + 30,
    objective: null,
    withObjective: false,
  };
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<ProjectionSettings>;
    const found = { ...defaults, ...saved };
    // An horizon left in the past moves with the years.
    if (found.horizon <= year) found.horizon = year + 30;
    return found;
  } catch {
    return defaults;
  }
}

export function planOf(settings: ProjectionSettings): ProjectionPlan {
  const { scope: _scope, withObjective, ...plan } = settings;
  return { ...plan, objective: withObjective ? plan.objective : null };
}

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function svgNode(tag: string, attributes: Record<string, string | number>, text = ""): SVGElement {
  const created = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) created.setAttribute(key, String(value));
  created.textContent = text;
  return created;
}

const rateText = (value: number) => `${value.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} %`;
const euros = (value: number) => montant(value, 0);
const readNumber = (input: HTMLInputElement) => Number(input.value.replace(/\s/g, "").replace(",", "."));

/** A sentence of text and bold parts, built without HTML. */
function sentence(...parts: (string | [string, string?])[]): HTMLLIElement {
  const item = node("li");
  for (const part of parts) {
    if (typeof part === "string") item.append(part);
    else item.append(node("b", part[1] ?? "", part[0]));
  }
  return item;
}

export function createProjectionView() {
  const page = document.querySelector<HTMLElement>("#projectionPage")!;
  const settings = readProjection();
  let rates: PastRates | null = null;
  let result: Projection | null = null;
  let ticket = 0;
  let timer = 0;

  // ---- The five sentences ----
  const input = (value: number, className = "", width = "") => {
    const found = node("input", className);
    found.inputMode = "decimal";
    found.value = String(value).replace(".", ",");
    if (width) found.style.width = width;
    return found;
  };
  const scope = node("select");
  for (const [key, label] of SCOPES) scope.add(new Option(label, key));
  scope.value = settings.scope;
  const start = node("b", "num");
  const monthly = input(settings.monthly, "saisie-perso");
  const payUntil = input(settings.payUntil, "", "70px");
  const withdrawal = input(settings.yearlyWithdrawal, "saisie-perso");
  const withdrawFrom = input(settings.withdrawFrom, "", "70px");
  const rate = input(settings.rate, "", "70px");
  const horizon = input(settings.horizon, "", "70px");
  const objectiveOn = node("input");
  objectiveOn.type = "checkbox";
  objectiveOn.checked = settings.withObjective;
  const objective = input(settings.objective ?? 0, "saisie-perso");
  const averages = node("div", "choix-moyennes");

  const line = (number: string, ...parts: (string | Node)[]) => {
    const found = node("div", "phrase-projection");
    found.append(node("span", "pastille", number), ...parts);
    return found;
  };
  const objectiveLabel = node("label", "case-frais");
  objectiveLabel.append(objectiveOn, " avec un objectif de ", objective, " €");
  const hypotheses = node("div", "carte-projection");
  hypotheses.append(
    node("h2", "", "Tes hypothèses"),
    line("1", "Je pars de ", start, " (valeur de ", scope, ")"),
    line("2", "Je verse ", monthly, " € par mois jusqu'en ", payUntil),
    line("3", "Je retire ", withdrawal, " € par an à partir de ", withdrawFrom),
    line("4", "Avec un rendement moyen de ", rate, " % par an"),
    averages,
    line("5", "Jusqu'en ", horizon, objectiveLabel),
  );

  const error = node("p", "erreur-frais");
  error.hidden = true;
  const answer = node("ul", "reponse-projection saisie-perso");
  const figures = node("div", "frais-chiffres quatre");
  const result1 = node("div", "carte-projection");
  result1.append(node("h2", "", "Ce que ça donne"), error, answer, figures);

  const chart = node("div", "objectif-courbe saisie-perso");
  const legend = node("div", "legende-objectif");
  for (const [className, label] of [
    ["verse", "Ce que tu as versé (net des retraits)"],
    ["gains", "Ce que les gains ont ajouté"],
    ["sans", "Sans les retraits"],
    ["fourchette", "Si le rendement était 2 points plus bas ou plus haut"],
  ]) {
    const item = node("span");
    item.append(node("i", className), label);
    legend.append(item);
  }
  const tableBox = node("details", "revisions-objectif");
  tableBox.append(node("summary", "", "Voir le tableau année par année"));
  const table = node("table", "donnees saisie-perso");
  tableBox.append(table);
  const result2 = node("div", "carte-projection");
  result2.append(
    node("h2", "", "Évolution année par année"),
    chart,
    legend,
    tableBox,
    node(
      "p",
      "aide",
      `Rendement appliqué chaque mois, versements en fin de mois, retraits répartis sur l'année. Hors impôts et frais. ${PROJECTION_NOTE}`,
    ),
  );
  page.replaceChildren(hypotheses, result1, result2);

  function renderAverages(): void {
    averages.replaceChildren();
    const offers: [string, number, string][] = [];
    if (rates?.portfolio && !estDiscret()) {
      const found = rates.portfolio;
      offers.push([found.label, found.rate, `${found.from.slice(0, 4)} → aujourd'hui`]);
    } else if (rates?.portfolioNote && !estDiscret()) {
      averages.append(node("span", "tres-discret", `Mon portefeuille : ${rates.portfolioNote.toLowerCase()}`));
    }
    for (const found of rates?.passive ?? []) offers.push([found.label, found.rate, `jusqu'au ${found.to.split("-").reverse().join("/")}`]);
    for (const [label, value, period] of offers) {
      const button = node("button");
      button.type = "button";
      const rounded = Math.round(value * 10) / 10;
      button.setAttribute("aria-pressed", String(rounded === settings.rate));
      button.append(`${label} `, node("small", "", `${rateText(rounded)} · ${period}`));
      button.addEventListener("click", () => {
        rate.value = String(rounded).replace(".", ",");
        changed();
      });
      averages.append(button);
    }
    if (!offers.length && !averages.childElementCount) {
      averages.append(node("span", "tres-discret", "Aucune moyenne passée disponible : saisis le rendement que tu veux essayer."));
    }
  }

  function render(): void {
    renderAverages();
    if (!result) return;
    const found = result;
    start.textContent = euros(found.start);
    const main = found.main.years;
    const last = main[main.length - 1];
    const lower = found.lower.years[found.lower.years.length - 1];
    const higher = found.higher.years[found.higher.years.length - 1];
    const without = found.withoutWithdrawals.years[found.withoutWithdrawals.years.length - 1];
    const plan = planOf(settings);
    const items: HTMLLIElement[] = [];
    if (!last) {
      answer.replaceChildren();
      return;
    }
    items.push(
      sentence(
        `En ${last.year}, ton portefeuille vaudrait environ `,
        [euros(last.end)],
        ` (entre ${euros(lower.end)} et ${euros(higher.end)} si le rendement était 2 points plus bas ou plus haut).`,
      ),
    );
    if (plan.yearlyWithdrawal > 0) {
      items.push(
        sentence(
          `Tes retraits de ${euros(plan.yearlyWithdrawal)} par an lui enlèveraient `,
          [euros(without.end - last.end)],
          ` d'ici ${last.year} : sans eux, il vaudrait ${euros(without.end)}.`,
        ),
      );
      const covered = main.find((year) => year.year === found.coveredFrom);
      if (found.main.exhausted) items.push(sentence([`Le capital serait épuisé en ${found.main.exhausted}.`, "baisse"]));
      else if (covered && covered.year <= plan.withdrawFrom)
        items.push(
          sentence(
            `Dès la première année, les gains (${euros(covered.gains)}) couvrent tes retraits : `,
            ["ils ne pèsent pas sur le capital.", "hausse"],
          ),
        );
      else if (covered)
        items.push(
          sentence(
            "Les premières années, tes retraits dépassent les gains. ",
            [`À partir de ${covered.year}`, "hausse"],
            `, les gains de l'année (${euros(covered.gains)}) couvrent ce que tu retires : le portefeuille continue de monter malgré les retraits.`,
          ),
        );
      else if (plan.withdrawFrom <= last.year)
        items.push(sentence(`Jusqu'en ${last.year}, les gains d'une année ne couvrent jamais tes retraits : le capital baisse chaque année de retrait.`));
      else items.push(sentence(`Tes retraits commencent après ${last.year} : allonge l'horizon pour les voir.`));
      if (plan.withdrawFrom <= last.year)
        items.push(
          sentence(
            `Au début des retraits, en ${Math.max(plan.withdrawFrom, main[0].year)}, tu pourrais retirer jusqu'à `,
            [euros(found.sustainable)],
            ` par an sans entamer le capital, à ${rateText(plan.rate)} par an.`,
          ),
        );
    }
    if (plan.objective) {
      items.push(
        found.reachedIn
          ? sentence(`Ton objectif de ${euros(plan.objective)} serait atteint en `, [String(found.reachedIn)], ".")
          : sentence(`Ton objectif de ${euros(plan.objective)} ne serait pas atteint avant ${last.year}.`),
      );
    }
    answer.replaceChildren(...items);

    const total = (pick: (year: ProjectionYear) => number) => main.reduce((sum, year) => sum + pick(year), 0);
    const figure = (label: string, value: string, sub: string) => {
      const box = node("div", "frais-chiffre");
      box.append(node("div", "lib", label), node("div", "val num", value), node("div", "sous", sub));
      return box;
    };
    figures.replaceChildren(
      figure("Tu verses", euros(total((year) => year.paid)), plan.monthly > 0 ? `jusqu'en ${plan.payUntil}` : "aucun versement"),
      figure("Tu retires", euros(total((year) => year.withdrawn)), plan.yearlyWithdrawal > 0 ? `à partir de ${plan.withdrawFrom}` : "aucun retrait"),
      figure("Les gains ajoutent", euros(total((year) => year.gains)), `à ${rateText(plan.rate)} par an`),
      figure(
        "Retraits couverts par les gains",
        found.main.exhausted ? "jamais" : found.coveredFrom ? `dès ${found.coveredFrom}` : plan.yearlyWithdrawal > 0 ? "jamais" : "—",
        found.main.exhausted ? `capital épuisé en ${found.main.exhausted}` : "",
      ),
    );
    drawChart(found, plan);
    drawTable(found.main, found.coveredFrom);
  }

  function drawChart(found: Projection, plan: ProjectionPlan): void {
    const width = 820;
    const height = 300;
    const margin = { left: 60, right: 12, top: 14, bottom: 26 };
    const first = Number(found.today.slice(0, 4));
    const points = [{ year: first, end: found.start, paidNet: found.start }, ...found.main.years];
    const series = (run: ProjectionRun) => [{ year: first, end: found.start }, ...run.years];
    const lastYear = points[points.length - 1].year;
    const top =
      Math.max(
        ...found.withoutWithdrawals.years.map((year) => year.end),
        ...found.higher.years.map((year) => year.end),
        plan.objective ?? 0,
        found.start,
        1,
      ) * 1.05;
    const x = (year: number) => margin.left + ((year - first) / Math.max(1, lastYear - first)) * (width - margin.left - margin.right);
    const y = (value: number) => height - margin.bottom - (Math.max(0, value) / top) * (height - margin.top - margin.bottom);
    const pairs = (list: { year: number }[], pick: (item: never) => number) =>
      list.map((item) => `${x(item.year).toFixed(1)},${y(pick(item as never)).toFixed(1)}`);
    const svg = svgNode("svg", { viewBox: `0 0 ${width} ${height}`, role: "img" }) as SVGSVGElement;
    svg.setAttribute("aria-label", estDiscret() ? "Courbe masquée" : `Projection jusqu'en ${lastYear}`);
    const step = top > 800_000 ? 200_000 : top > 300_000 ? 100_000 : top > 120_000 ? 50_000 : top > 40_000 ? 20_000 : 5_000;
    for (let value = 0; value <= top; value += step) {
      svg.append(svgNode("line", { x1: margin.left, x2: width - margin.right, y1: y(value), y2: y(value), class: "grille" }));
      svg.append(svgNode("text", { x: margin.left - 6, y: y(value) + 4, "text-anchor": "end" }, estDiscret() ? MASQUE : `${(value / 1000).toLocaleString("fr-FR")} k€`));
    }
    const every = Math.max(1, Math.ceil((lastYear - first) / 8));
    for (let year = first; year <= lastYear; year += every) {
      svg.append(svgNode("text", { x: x(year), y: height - 8, "text-anchor": "middle" }, String(year)));
    }
    if (plan.yearlyWithdrawal > 0 && plan.withdrawFrom <= lastYear) {
      const from = x(Math.max(first, plan.withdrawFrom - 1));
      svg.append(svgNode("rect", { x: from, y: margin.top, width: x(lastYear) - from, height: height - margin.top - margin.bottom, class: "zone-retraits" }));
      svg.append(svgNode("text", { x: from + 4, y: margin.top + 12 }, "retraits"));
    }
    const band = [...pairs(series(found.higher), (item: { end: number }) => item.end), ...pairs(series(found.lower), (item: { end: number }) => item.end).reverse()];
    svg.append(svgNode("polygon", { points: band.join(" "), class: "fourchette" }));
    const paid = (item: { end: number; paidNet: number }) => Math.min(item.end, Math.max(0, item.paidNet));
    const top_ = pairs(points, (item: { end: number }) => item.end);
    const paidLine = pairs(points, paid);
    svg.append(svgNode("polygon", { points: [...top_, ...[...paidLine].reverse()].join(" "), class: "gains" }));
    svg.append(svgNode("polygon", { points: [...paidLine, `${x(lastYear)},${y(0)}`, `${x(first)},${y(0)}`].join(" "), class: "verse" }));
    svg.append(svgNode("polyline", { points: pairs(series(found.withoutWithdrawals), (item: { end: number }) => item.end).join(" "), class: "sans" }));
    svg.append(svgNode("polyline", { points: top_.join(" "), class: "valeur" }));
    if (plan.objective) {
      svg.append(svgNode("line", { x1: margin.left, x2: width - margin.right, y1: y(plan.objective), y2: y(plan.objective), class: "cible" }));
      svg.append(svgNode("text", { x: width - margin.right, y: y(plan.objective) - 5, "text-anchor": "end", class: "texte-cible" }, "objectif"));
    }
    const covered = found.main.years.find((year) => year.year === found.coveredFrom);
    if (covered) {
      svg.append(svgNode("circle", { cx: x(covered.year), cy: y(covered.end), r: 4.5, class: "point-couvert" }));
      svg.append(svgNode("text", { x: x(covered.year) + 8, y: y(covered.end) + 16, class: "texte-couvert" }, "gains ≥ retraits"));
    }
    if (found.main.exhausted) svg.append(svgNode("circle", { cx: x(found.main.exhausted), cy: y(0), r: 4.5, class: "point-epuise" }));
    chart.replaceChildren(svg);
  }

  function drawTable(run: ProjectionRun, covered: number | undefined): void {
    const head = node("tr");
    for (const text of ["Année", "Début", "Versé", "Retiré", "Gains", "Fin"]) head.append(node("th", "", text));
    const thead = node("thead");
    thead.append(head);
    const body = node("tbody");
    for (const year of run.years) {
      const tr = node("tr", year.year === covered ? "repere" : "");
      const end = node("td", "num");
      end.append(node("b", "", euros(year.end)));
      tr.append(
        node("td", "", year.months < 12 ? `${year.year} (${year.months} mois)` : String(year.year)),
        node("td", "num", euros(year.start)),
        node("td", "num", euros(year.paid)),
        node("td", "num", year.withdrawn ? `− ${euros(year.withdrawn)}` : "—"),
        node("td", "num", euros(year.gains)),
        end,
      );
      body.append(tr);
    }
    table.replaceChildren(thead, body);
  }

  function read(): boolean {
    const numbers = {
      monthly: readNumber(monthly),
      payUntil: Math.round(readNumber(payUntil)),
      yearlyWithdrawal: readNumber(withdrawal),
      withdrawFrom: Math.round(readNumber(withdrawFrom)),
      rate: readNumber(rate),
      horizon: Math.round(readNumber(horizon)),
      objective: readNumber(objective),
    };
    if (Object.values(numbers).some((value) => !Number.isFinite(value))) {
      error.hidden = false;
      error.textContent = "Un nombre n'est pas lisible.";
      return false;
    }
    Object.assign(settings, numbers, { scope: scope.value, withObjective: objectiveOn.checked && numbers.objective > 0 });
    localStorage.setItem(KEY, JSON.stringify(settings));
    return true;
  }

  async function load(): Promise<void> {
    const mine = ++ticket;
    try {
      const found = await projectionRun(settings.scope, planOf(settings));
      if (mine !== ticket) return;
      error.hidden = true;
      result = found;
      render();
    } catch (problem) {
      if (mine !== ticket) return;
      error.hidden = false;
      error.textContent = errorText(problem);
    }
  }

  function changed(): void {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      if (read()) load().catch(() => undefined);
    }, 200);
  }
  for (const field of [monthly, payUntil, withdrawal, withdrawFrom, rate, horizon, objective]) field.addEventListener("input", changed);
  objectiveOn.addEventListener("change", changed);
  scope.addEventListener("change", () => {
    changed();
    pastRates(scope.value)
      .then((found) => {
        rates = found;
        renderAverages();
      })
      .catch(() => undefined);
  });
  onDiscret(render);

  return {
    async refresh(): Promise<void> {
      rates = await pastRates(settings.scope).catch(() => null);
      await load();
    },
  };
}
