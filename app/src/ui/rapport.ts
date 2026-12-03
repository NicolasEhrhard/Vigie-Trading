// Printable reports (§ 5.2 of PLAN-3): built in `#rapport` just before printing, then emptied.
// Every text goes through `textContent`. The amounts are never hidden: the report is for the user.
import { bilanGet, printPage, type Bilan, type BilanPoint, type CostColumn, type Costs, type Group, type Scope } from "../api";
import { dateFr, eur, eurSigne, MOIS, nomCompte, nombre, parisDay, pct, quantite, sens } from "../format";
import { isMac } from "../platform";

const SVG = "http://www.w3.org/2000/svg";
const ONE_DECIMAL = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 1 });
const SCOPE_LABELS: Record<Scope, string> = { ALL: "Tous les comptes", PEA: "PEA", CTO: "CTO", CRYPTO: "Crypto" };

type Cell = string | { text: string; className?: string; note?: string };

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  if (className) created.className = className;
  if (text !== undefined) created.textContent = text;
  return created;
}

function table(head: string[], rows: Cell[][], className = ""): HTMLTableElement {
  const result = el("table", className);
  const headRow = el("tr");
  for (const label of head) headRow.appendChild(el("th", "", label));
  result.appendChild(el("thead")).appendChild(headRow);
  const body = result.appendChild(el("tbody"));
  for (const row of rows) {
    const line = body.appendChild(el("tr"));
    for (const cell of row) {
      if (typeof cell === "string") line.appendChild(el("td", "", cell));
      else {
        const added = line.appendChild(el("td", cell.className ?? "", cell.text));
        if (cell.note) added.appendChild(el("small", "", cell.note));
      }
    }
  }
  return result;
}

const gainCell = (value: number, decimals: 0 | 2 = 2): Cell => ({ text: eurSigne(value, decimals), className: sens(value) });
const today = () => dateFr(parisDay(Date.now() / 1000));

function host(): HTMLElement {
  let found = document.querySelector<HTMLElement>("#rapport");
  if (!found) {
    found = el("section");
    found.id = "rapport";
    document.body.appendChild(found);
  }
  return found;
}

function header(title: string, scope: string): HTMLElement[] {
  return [el("h1", "", title), el("p", "edition", `Vigie · ${scope} · édité le ${today()}`)];
}

/** Prints what is in `#rapport`, with `name` as the file name proposed for the PDF. */
async function print(content: HTMLElement[], name: string): Promise<void> {
  const target = host();
  target.replaceChildren(...content);
  const title = document.title;
  const done = () => {
    target.replaceChildren();
    document.title = title;
  };
  window.addEventListener("afterprint", done, { once: true });
  document.title = name;
  try {
    if (isMac) await printPage();
    else window.print();
  } catch (error) {
    window.removeEventListener("afterprint", done);
    done();
    throw error;
  }
}

// ---------- Bilan ----------

/** One line of « Ce que ça coûte »: the value of the year shown, then since the first operation. */
export interface CostRow {
  label: string;
  note?: string;
  values: { text: string; note?: string }[];
  total?: boolean;
}

/** The table of the costs (§ 5.8), shared by the screen and the report; `money` writes an amount. */
export function costRows(costs: Costs, money: (value: number) => string): CostRow[] {
  const row = (label: string, value: (column: CostColumn) => number | undefined, note?: string): CostRow => ({
    label,
    note,
    values: [costs.year, costs.all].map((column) => {
      const found = value(column);
      return { text: found === undefined ? "—" : money(found) };
    }),
  });
  const funds = row("Frais courants des ETF", (column) => column.fundFees);
  [costs.year, costs.all].forEach((column, index) => {
    if (column.unknownFunds) funds.values[index].note = `frais courants inconnus pour ${column.unknownFunds} ETF`;
  });
  return [
    row("Frais d'ordres", (column) => column.orders),
    funds,
    row("Impôts retenus", (column) => column.withheld),
    row("Impôt estimé", (column) => column.estimatedTax, "estimation"),
    row("Coût de sortie actuel", (column) => column.exit),
    { ...row("Total des frais et impôts", (column) => column.total), total: true },
  ];
}

/** The two sentences under the table. */
export function costSentences(costs: Costs, money: (value: number) => string): string[] {
  const sentences = [
    costs.sharePct === undefined
      ? "Part de tes gains : —"
      : `Les frais et impôts représentent ${ONE_DECIMAL.format(costs.sharePct)} % de ce que ton portefeuille a produit depuis l'origine.`,
  ];
  if (costs.yearlyFundFees !== undefined) {
    sentences.push(`Au rythme actuel, les frais courants de tes ETF coûtent ${money(costs.yearlyFundFees)} sur 12 mois.`);
  }
  return sentences;
}

/** Value (line) and money put in (steps) of the year, drawn by hand: 180 × 60 mm. */
function curveSvg(points: BilanPoint[]): SVGSVGElement {
  const W = 680;
  const H = 226;
  const left = 70;
  const bottom = 20;
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  svg.setAttribute("width", "180mm");
  svg.setAttribute("height", "60mm");
  const add = (tag: string, attributes: Record<string, string>, text?: string) => {
    const shape = document.createElementNS(SVG, tag);
    for (const [key, value] of Object.entries(attributes)) shape.setAttribute(key, value);
    if (text !== undefined) shape.textContent = text;
    svg.appendChild(shape);
    return shape;
  };
  if (points.length < 2) {
    add("text", { x: String(W / 2), y: String(H / 2), "text-anchor": "middle", "font-size": "12", fill: "#555" }, "Pas assez de données pour tracer la courbe.");
    return svg;
  }
  const numbers = points.flatMap((point) => [point.value, point.invested]);
  let low = Math.min(...numbers);
  let high = Math.max(...numbers);
  if (high === low) high = low + 1;
  const margin = (high - low) * 0.05;
  low -= margin;
  high += margin;
  const x = (index: number) => left + (index / (points.length - 1)) * (W - left - 4);
  const y = (value: number) => 4 + (1 - (value - low) / (high - low)) * (H - bottom - 8);

  for (let tick = 0; tick < 4; tick++) {
    const value = low + ((tick + 0.5) / 4) * (high - low);
    add("line", { x1: String(left), x2: String(W - 4), y1: String(y(value)), y2: String(y(value)), stroke: "#e2e2e2", "stroke-width": "0.6" });
    add("text", { x: String(left - 6), y: String(y(value) + 4), "text-anchor": "end", "font-size": "10", fill: "#555" }, eur(value, 0));
  }
  // One label per month; a month too short to hold its label (begun late) has none.
  const starts: { index: number; month: number }[] = [];
  points.forEach((point, index) => {
    const month = Number(point.day.slice(5, 7));
    if (!starts.length || starts[starts.length - 1].month !== month) starts.push({ index, month });
  });
  starts.forEach((start, k) => {
    const next = starts[k + 1];
    if (next && x(next.index) - x(start.index) < 34) return;
    add("text", { x: String(x(start.index)), y: String(H - 4), "font-size": "10", fill: "#555" }, MOIS[start.month - 1]);
  });
  const steps = points.map((point, index) =>
    index === 0 ? `${x(0)},${y(point.invested)}` : `${x(index)},${y(points[index - 1].invested)} ${x(index)},${y(point.invested)}`,
  );
  add("polyline", { points: steps.join(" "), fill: "none", stroke: "#888", "stroke-width": "1.2", "stroke-dasharray": "4 3" });
  add("polyline", { points: points.map((point, index) => `${x(index)},${y(point.value)}`).join(" "), fill: "none", stroke: "#1f4e79", "stroke-width": "1.6" });
  return svg;
}

function legend(): HTMLElement {
  const line = el("p", "legende");
  line.append(el("span", "trait-valeur"), " Valeur   ", el("span", "trait-investi"), " Argent investi");
  return line;
}

function groupsTable(title: string, groups: Group[]): HTMLElement {
  const box = el("div");
  box.appendChild(el("h3", "", title));
  box.appendChild(
    groups.length
      ? table(["", "Valeur", "Part"], groups.map((group) => [group.label, eur(group.value, 0), `${nombre(group.pct)} %`]))
      : el("p", "", "Aucune ligne."),
  );
  return box;
}

function bilanReport(bilan: Bilan, scope: Scope, year: number): HTMLElement[] {
  const parts: HTMLElement[] = header(`Bilan ${year}`, SCOPE_LABELS[scope]);

  parts.push(el("h2", "", "Chiffres clés"));
  const figures = el("div", "chiffres");
  const figure = (label: string, value: string, note?: string, className = "") => {
    const box = figures.appendChild(el("div"));
    box.append(el("span", "", label), el("b", className, value));
    if (note) box.appendChild(el("small", "", note));
  };
  figure("Valeur actuelle", eur(bilan.total, 0), bilan.totalIsClose ? "cours de clôture" : undefined);
  figure("Gain du jour", eurSigne(bilan.today.gain), pct(bilan.today.pct), sens(bilan.today.gain));
  for (const period of bilan.periods) figure(period.label, eurSigne(period.gain, 0), pct(period.pct), sens(period.gain));
  if (bilan.irr !== undefined) figure("Rendement annuel moyen", pct(bilan.irr), bilan.irrNote, sens(bilan.irr));
  parts.push(figures);

  parts.push(el("h2", "", "Valeur et argent investi"));
  const ofYear = bilan.curve.filter((point) => point.day.startsWith(`${year}-`));
  parts.push(legend(), el("div", "courbe"));
  parts[parts.length - 1].appendChild(curveSvg(ofYear.length >= 2 ? ofYear : bilan.curve));

  parts.push(el("h2", "", `Gains par mois en ${year}`));
  const byMonth = new Map(bilan.months.map((month) => [month.month, month]));
  const monthRows: Cell[][] = MOIS.map((label, index) => {
    const month = byMonth.get(index + 1);
    return month ? [label, gainCell(month.gain, 0), pct(month.pct)] : [label, "—", "—"];
  });
  const total = bilan.months.reduce((sum, month) => sum + month.gain, 0);
  monthRows.push([{ text: "Total", className: "total" }, { text: eurSigne(total, 0), className: `total ${sens(total)}` }, ""]);
  parts.push(table(["Mois", "Gain", "%"], monthRows, "mois"));

  parts.push(el("h2", "", "Répartition"));
  const split = el("div", "cote-a-cote");
  split.append(groupsTable("Par compte", bilan.allocation.account), groupsTable("Par type", bilan.allocation.kind));
  parts.push(split);

  parts.push(el("h2", "", "Positions"));
  const held = bilan.positions.filter((position) => !position.soldOn);
  const sold = bilan.positions.filter((position) => position.soldOn);
  const rows: Cell[][] = [...held, ...sold].map((position) => {
    const name = position.soldOn ? `${position.name} (vendue le ${dateFr(position.soldOn)})` : position.name;
    const gone = Boolean(position.soldOn);
    const row: Cell[] = [
      name,
      nomCompte(position.account),
      gone ? "—" : quantite(position.qty),
      gone ? "—" : nombre(position.pru),
      gone ? "—" : eur(position.value, 0),
      gone ? "—" : `${nombre(position.weightPct)} %`,
      gone ? "—" : gainCell(position.latent, 0),
      position.dividends > 0 ? eur(position.dividends) : "—",
      gainCell(position.yearGain, 0),
    ];
    return gone ? row.map((cell) => (typeof cell === "string" ? { text: cell, className: "vendue" } : { ...cell, className: `${cell.className} vendue` })) : row;
  });
  parts.push(
    rows.length
      ? table(["Titre", "Compte", "Quantité", "Prix de revient", "Valeur", "Poids", "Gain latent", "Dividendes", `Gain ${year}`], rows, "positions")
      : el("p", "", "Aucune position."),
  );

  parts.push(el("h2", "", "Ce que ça coûte"));
  const costs: Cell[][] = costRows(bilan.costs, eur).map((line) => {
    const className = line.total ? "total" : "";
    return [
      { text: line.label, className, note: line.note },
      ...line.values.map((value) => ({ ...value, className })),
    ];
  });
  parts.push(table(["Poste", String(year), "Depuis l'origine"], costs, "couts"));
  parts.push(...costSentences(bilan.costs, eur).map((sentence) => el("p", "", sentence)));

  parts.push(el("p", "pied", "Chiffres calculés par Vigie à partir des opérations Trade Republic synchronisées. Ils peuvent différer des relevés officiels."));
  return parts;
}

/** The Bilan of `year` for `scope`, through the print dialog. */
export async function imprimerBilan(scope: Scope, year: number): Promise<void> {
  const bilan = await bilanGet(scope, year);
  await print(bilanReport(bilan, scope, year), `Vigie - Bilan ${year} - ${SCOPE_LABELS[scope]}`);
}
