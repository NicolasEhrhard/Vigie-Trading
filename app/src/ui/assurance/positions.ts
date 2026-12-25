// The page Positions of a connection of life insurance: what the contracts hold, the price of the
// one chosen, and what each is worth.
import type { InsuranceContract, InsuranceSupport, InsuranceView } from "../../api";
import { dateFr, estDiscret, MASQUE, montant, montantSigne, nombre, parts, pctPerso, sensPerso } from "../../format";
import { button, node } from "../courtiers/commun";
import { createCurve } from "./courbe";

export const KINDS: [InsuranceSupport["kind"], string][] = [
  ["FUND", "ETF et fonds"],
  ["REAL_ESTATE", "Immobilier"],
  ["EURO", "Fonds en euros"],
];
const kindName = (kind: InsuranceSupport["kind"]) => KINDS.find(([one]) => one === kind)?.[1] ?? "";

interface Held {
  key: string;
  contract: InsuranceContract;
  support: InsuranceSupport;
}

/** Every line, with a key that stays the same from one statement to the next. */
function lines(view: InsuranceView): Held[] {
  const seen = new Map<string, number>();
  return view.contracts.flatMap((contract) =>
    contract.supports.map((support) => {
      const same = `${contract.id}|${support.isin ?? support.name}`;
      const rank = seen.get(same) ?? 0;
      seen.set(same, rank + 1);
      return { key: `${same}|${rank}`, contract, support };
    }),
  );
}

export const contractName = (contract: InsuranceContract) => `${contract.product} · ${contract.number}`;

export function createPositions(root: HTMLElement) {
  const list = node("aside", "colonne colonne-supports");
  const centre = node("div", "centre-support");
  const table = node("aside", "colonne colonne-gains");
  root.append(list, centre, table);
  const curve = createCurve();
  let view: InsuranceView | null = null;
  let selected: string | null = null;

  function renderList(held: Held[], several: boolean): void {
    const parts: HTMLElement[] = [node("h2", "", "Mes supports")];
    for (const contract of view!.contracts) {
      if (several) parts.push(node("h3", "contrat", contractName(contract)));
      for (const [kind, name] of KINDS) {
        const mine = held.filter((one) => one.contract === contract && one.support.kind === kind);
        if (!mine.length) continue;
        const items = node("ul");
        for (const { key, support } of mine) {
          const line = button("", "ligne-titre", () => {
            selected = key;
            render();
          });
          line.dataset.cle = key;
          line.title = support.name;
          line.setAttribute("aria-current", String(key === selected));
          const names = node("span", "noms");
          names.append(node("div", "n", support.name));
          line.append(names, node("span", "droite num", support.price === undefined ? "" : nombre(support.price)));
          const item = node("li");
          item.append(line);
          items.append(item);
        }
        parts.push(node("h3", "groupe", name), items);
      }
    }
    list.replaceChildren(...parts);
  }

  function renderCentre({ support, contract }: Held): void {
    const head = node("div", "entete");
    const title = node("div");
    title.append(node("h1", "", support.name), node("div", "infos", support.isin ?? kindName(support.kind)));
    const price = node("div");
    price.append(
      node("div", "prix num", support.price === undefined ? montant(support.value) : `${nombre(support.price)} €`),
      node("div", "infos", support.fromMarket ? `au ${dateFr(support.priceDay)}` : `au relevé du ${dateFr(contract.day)}`),
    );
    head.append(title, price);
    if (support.gain) {
      const { amount, pct } = support.gain;
      const gain = node("div", sensPerso(amount));
      gain.append(node("div", "prix num", montantSigne(amount, 0)));
      if (pct !== undefined) gain.append(node("div", "num", pctPerso(pct)));
      head.append(gain);
    }
    const amounts = support.units === undefined;
    centre.replaceChildren(head, curve.element);
    // The history of a fund the market does not price is made of statements, whatever the last
    // price is; that of the others, of closes.
    if (amounts && estDiscret()) {
      curve.hide();
      return;
    }
    curve.draw({
      points: support.history,
      statements: !support.historyFromMarket,
      steps: !amounts && !support.historyFromMarket,
      cost: support.cost,
      name: `${support.historyFromMarket ? "Cours" : "Relevés"} de ${support.name}`,
    });
    if (!support.historyFromMarket && support.history.length > 1) {
      centre.append(node("p", "source", "Chaque point est un de tes relevés."));
    }
  }

  function renderTable(held: Held[], several: boolean): void {
    const created = node("table");
    const head = created.createTHead().insertRow();
    for (const [i, name] of ["Support", "Valeur", "Gain"].entries()) head.append(node("th", i ? "num" : "", name));
    const body = created.createTBody();
    for (const { support, contract } of [...held].sort((a, b) => b.support.value - a.support.value)) {
      const name = node("td", "", support.name);
      if (support.units !== undefined) {
        name.append(node("span", "sous num", `${estDiscret() ? MASQUE : parts(support.units)} parts`));
      }
      if (several) name.append(node("span", "sous", contract.number));
      const pct = support.gain?.pct;
      body.insertRow().append(
        name,
        node("td", "num", montant(support.value, 0)),
        node("td", `num ${pct === undefined ? "" : sensPerso(pct)}`, pct === undefined ? "—" : pctPerso(pct)),
      );
    }
    table.replaceChildren(node("h2", "", "Positions"), created);
  }

  function render(): void {
    if (!view || !root.offsetParent) return;
    const held = lines(view);
    const chosen = held.find((one) => one.key === selected) ?? held[0];
    if (!chosen) return;
    selected = chosen.key;
    const several = view.contracts.length > 1;
    // The keyboard stays on the line it had chosen.
    const focused = (document.activeElement as HTMLElement | null)?.dataset.cle;
    const scroll = list.scrollTop;
    renderList(held, several);
    list.scrollTop = scroll;
    if (focused) list.querySelector<HTMLElement>(`[data-cle="${CSS.escape(focused)}"]`)?.focus();
    renderCentre(chosen);
    renderTable(held, several);
  }

  return {
    selected: () => selected,
    render,
    show(next: InsuranceView | null): void {
      view = next;
      if (next) return render();
      curve.remove();
      for (const part of [list, centre, table]) part.replaceChildren();
    },
    choose(key: string | null): void {
      selected = key;
    },
  };
}
