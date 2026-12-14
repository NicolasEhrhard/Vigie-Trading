// « Dans 12 mois » of the sheet: where the price could be, computed by the core from what
// exists. Nothing is typed.
import { outlookGet, type PriceOutlook, type OutlookCase, type OutlookCases } from "../api";
import { montantSigne, nombre, onDiscret, pct, sens, sensPerso } from "../format";
import { devise, node } from "./outils";

const COLUMNS = ["", "Mauvais cas", "Cas du milieu", "Bon cas"];
const KEYS = ["low", "mid", "high"] as const;

function row(label: string, cases: OutlookCases, cell: (one: OutlookCase) => HTMLElement): HTMLTableRowElement {
  const line = node("tr");
  line.append(node("th", "g", label), ...KEYS.map((key) => cell(cases[key])));
  return line;
}

function price(unit: string) {
  return (one: OutlookCase) => {
    const cell = node("td", "num");
    cell.append(
      node("div", "projection-prix", `${nombre(one.price)} ${unit}`),
      node("div", sens(one.changePct), pct(one.changePct)),
    );
    return cell;
  };
}

/** What the case changes on the line held: an amount of the user's. */
const gain = (one: OutlookCase) => node("td", `num ${sensPerso(one.gain ?? 0)}`, montantSigne(one.gain ?? 0, 0));

function parts(found: PriceOutlook): HTMLElement[] {
  const unit = devise(found.currency);
  const { past, analysts } = found;
  if (!past && !analysts) {
    return [node("p", "discret", "Moins de 3 ans de cours et aucun objectif d'analystes : rien à calculer.")];
  }
  const table = node("table", "donnees projection");
  const head = node("tr");
  head.append(...COLUMNS.map((title) => node("th", "", title)));
  const body = node("tbody");
  if (past) body.append(row("D'après son passé", past, price(unit)));
  if (analysts) body.append(row(`D'après ${analysts.count} analystes`, analysts, price(unit)));
  const own = past ?? analysts!;
  if (own.mid.gain !== undefined) {
    body.append(row(past ? "Sur ta ligne, d'après son passé" : "Sur ta ligne", own, gain));
  }
  table.append(node("thead"), body);
  table.tHead!.append(head);
  const note = past
    ? `Sur ${past.years} ans, il a fini l'année en baisse ${past.downInTen} fois sur 10. Les deux cas extrêmes ont été dépassés 1 fois sur 10. Pas une prévision.`
    : "Moins de 3 ans de cours : rien à tirer de son passé. Pas une prévision.";
  return [table, node("p", "discret", note)];
}

export function createOutlook(host: HTMLElement, menu: HTMLElement) {
  let isin: string | null = null;
  let found: PriceOutlook | null = null;
  // Only the answer to the latest request is drawn.
  let ticket = 0;

  function draw(): void {
    host.hidden = menu.hidden = !found;
    if (!found) return host.replaceChildren();
    host.replaceChildren(node("h2", "", `Dans 12 mois · cours ${nombre(found.price)} ${devise(found.currency)}`), ...parts(found));
  }

  onDiscret(draw);

  return {
    /** Also called when the data of the sheet changed. */
    show(target: string): void {
      if (target !== isin) {
        isin = target;
        found = null;
        draw();
      }
      const mine = ++ticket;
      outlookGet(target)
        .then((value) => {
          if (mine !== ticket) return;
          found = value;
          draw();
        })
        .catch((error: unknown) => console.error(error));
    },
  };
}
