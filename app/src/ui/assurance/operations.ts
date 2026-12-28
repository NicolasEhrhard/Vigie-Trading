// The page Opérations of a connection of life insurance (PLAN-15): every operation since each
// contract was opened, the latest first, each opening on what it moved.
import type { InsuranceAccount, InsuranceContract, InsuranceView } from "../../api";
import { dateFr, estDiscret, MASQUE, montant, montantSigne, nombre, parts } from "../../format";
import { node } from "../courtiers/commun";
import { contractName } from "./positions";

function detail(movements: InsuranceAccount["operations"][number]["movements"]): HTMLElement {
  const table = node("table");
  const head = table.createTHead().insertRow();
  for (const [i, name] of ["Support", "Montant", "Valeur de part", "Parts"].entries()) head.append(node("th", i ? "num" : "", name));
  const body = table.createTBody();
  for (const { name, amount, price, units } of movements) {
    const moved = units === null ? "—" : estDiscret() ? MASQUE : `${units < 0 ? "−" : "+"}${parts(Math.abs(units))}`;
    body.insertRow().append(
      node("td", "", name),
      node("td", "num", montantSigne(amount)),
      node("td", "num", price === null ? "—" : nombre(price)),
      node("td", "num", moved),
    );
  }
  return table;
}

export function createOperations(root: HTMLElement) {
  let view: InsuranceView | null = null;
  /** The operations the person opened, kept open from one drawing to the next. */
  const opened = new Set<string>();

  function list(contract: InsuranceContract, several: boolean): HTMLElement {
    const section = node("section", "bloc");
    section.append(node("h2", "", several ? `Opérations · ${contractName(contract)}` : "Opérations"));
    if (!contract.account) {
      section.append(node("p", "infos", "Dépose le « Relevé de Situation » PDF de ton espace Linxea pour les voir."));
      return section;
    }
    // Counted from the oldest, so that a new operation does not move what was opened.
    const all = contract.account.operations;
    all.forEach((operation, i) => {
      const key = `${contract.id}|${all.length - i}`;
      const row = node("details");
      row.open = opened.has(key);
      row.addEventListener("toggle", () => (row.open ? opened.add(key) : opened.delete(key)));
      const summary = node("summary");
      summary.append(
        node("span", "num", dateFr(operation.day)),
        node("span", "", operation.label),
        node("span", "num", montant(operation.gross)),
      );
      row.append(summary, detail(operation.movements));
      section.append(row);
    });
    return section;
  }

  function render(): void {
    if (!view || !root.offsetParent) return;
    const { contracts } = view;
    root.replaceChildren(...contracts.map((contract) => list(contract, contracts.length > 1)));
  }

  return {
    render,
    show(next: InsuranceView | null): void {
      view = next;
      if (next) return render();
      opened.clear();
      root.replaceChildren();
    },
  };
}
