// The decisions by group and the passive reference of the Miroir (PLAN-5 § 5.8). Asked only when
// the user wants it: the reference needs its closes.
import { errorText, mirrorCompare, type Comparison, type ComparisonHorizon, type Scope } from "../api";
import { dateFr, montant, pct, pctPerso } from "../format";
import { button, champ, choix, node } from "./outils";

const REFERENCES = [
  ["MSCI_WORLD", "MSCI World (ETF capitalisant)"],
  ["SP500", "S&P 500 (ETF capitalisant)"],
  ["CAC40", "CAC 40 (sans dividendes)"],
] as const;
const GROUPS = {
  AFTER_RISE: "Achats après plus de 10 % de hausse en 20 séances",
  LOWER: "Renforcements sous ton prix de revient",
  OTHER_BUYS: "Autres achats",
  SALES: "Ventes",
  AGITATED: "dont achats en marché agité",
  CONVICTION: "dont achats précédés d'une conviction validée",
} as const;
/** Below this number of operations, a median says nothing. */
const ENOUGH = 5;

function cell(horizon: ComparisonHorizon): HTMLTableCellElement {
  const made = node("td", "num");
  const enough = horizon.count >= ENOUGH && horizon.medianPct !== null;
  made.append(node("div", "", enough ? pct(horizon.medianPct!) : "—"));
  if (enough && horizon.medianExcessPct !== null) {
    made.append(node("div", "discret", `écart à la référence ${pct(horizon.medianExcessPct)}`));
  }
  const notes = [`${horizon.count} mesuré(s)`];
  if (horizon.open) notes.push(`${horizon.open} en cours`);
  if (horizon.missing) notes.push(`${horizon.missing} sans cours`);
  made.append(node("div", "discret", notes.join(" · ")));
  return made;
}

function table(heads: string[], rows: HTMLTableRowElement[]): HTMLElement {
  const made = node("table", "donnees");
  const head = node("tr");
  head.append(...heads.map((text) => node("th", "", text)));
  const body = node("tbody");
  body.append(...rows);
  made.createTHead().append(head);
  made.append(body);
  const wrap = node("div", "table-large");
  wrap.append(made);
  return wrap;
}

function row(cells: (string | HTMLTableCellElement)[]): HTMLTableRowElement {
  const made = node("tr");
  made.append(...cells.map((one, index) => (typeof one === "string" ? node("td", index ? "num" : "g", one) : one)));
  return made;
}

function result(found: Comparison): Node[] {
  const money = (value: number | null) => (value === null ? "—" : montant(value));
  const rate = (value: number | null) => (value === null ? "—" : pctPerso(value));
  const passive = found.passive;
  const parts: Node[] = [node("h3", "sur", `Le même argent placé sur ${found.label}`)];
  if (passive.missing) parts.push(node("p", "baisse", `Comparaison incomplète : ${passive.missing}.`));
  parts.push(
    table(
      ["", "Ton compte", found.label],
      [
        row(["Valeur aujourd'hui", money(passive.accountValue), money(passive.referenceValue)]),
        row(["Rendement annuel moyen", rate(passive.accountRatePct), rate(passive.referenceRatePct)]),
      ],
    ),
    node(
      "p",
      "aide",
      `Apports rejoués : ${montant(passive.contributed)}${passive.since ? ` depuis le ${dateFr(passive.since)}` : ""}. Un achat payé par une vente ou un dividende n'est pas un nouvel apport. Ton compte inclut ce qui reste de ces ventes, sans intérêts ; les retraits ne sont pas vus. La référence ne paie aucun frais. Pas de rendement avant un an d'historique.`,
    ),
    node("h3", "sur", "Par catégorie"),
    table(
      ["Catégorie", "Achats", "Ventes et dividendes", "Valeur", "Rendement annuel"],
      passive.categories.map((one) =>
        row([one.name, montant(one.bought), montant(one.returned), money(one.value), rate(one.ratePct)]),
      ),
    ),
    node("h3", "sur", "Ce que le cours a fait ensuite, par groupe de décisions"),
    table(
      ["Groupe", "1 mois", "3 mois", "6 mois", "12 mois"],
      found.groups.map((group) =>
        row([`${GROUPS[group.key]} (${group.operations})`, ...group.horizons.map(cell)]),
      ),
    ),
    node(
      "p",
      "aide",
      "Médiane de la variation du cours depuis le prix de l'opération, et écart à la référence sur les mêmes jours, à partir de cinq opérations. Marché agité : la référence à 10 % ou plus sous son plus haut des 60 séances précédentes. Des groupes différents ne prouvent aucune cause.",
    ),
  );
  return parts;
}

export function createComparison(initial: () => string, redraw: () => void) {
  let scope: Scope | null = null;
  let found: Comparison | null = null;
  let key = "";
  let busy = false;
  let failure = "";
  let ticket = 0;

  function ask(): void {
    const [mine, wanted] = [++ticket, scope!];
    busy = true;
    failure = "";
    redraw();
    mirrorCompare(wanted, key)
      .then((next) => {
        if (mine !== ticket) return;
        found = next;
      })
      .catch((error) => {
        if (mine !== ticket) return;
        found = null;
        failure = errorText(error);
      })
      .finally(() => {
        if (mine !== ticket) return;
        busy = false;
        redraw();
      });
  }

  return {
    /** The section, for the scope on screen. */
    section(shown: Scope): HTMLElement {
      if (shown !== scope) {
        scope = shown;
        found = null;
        failure = "";
        busy = false;
        ticket++;
      }
      key ||= REFERENCES.some(([name]) => name === initial()) ? initial() : "MSCI_WORLD";
      const made = node("section", "mesure");
      made.append(
        node("h2", "", "Tes décisions face à une référence"),
        node("p", "aide", "Tes apports rejoués sur un indice, et ce que les cours ont fait après tes achats et tes ventes."),
      );
      const list = choix(REFERENCES, key as (typeof REFERENCES)[number][0]);
      list.addEventListener("change", () => {
        key = list.value;
        found = null;
        redraw();
      });
      const run = button(busy ? "Calcul…" : "Comparer", ask);
      run.disabled = busy;
      const actions = node("div", "attentes-actions");
      actions.append(champ("Référence", list).box, run);
      made.append(actions);
      if (failure) made.append(node("p", "baisse", failure));
      if (found) made.append(...result(found));
      return made;
    },
  };
}
