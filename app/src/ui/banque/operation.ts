// An operation of the bank in a list, and what it is, which the person can change (PLAN-19, lot 181).
import { bankCategorise, type BankOperation, type BankSaid } from "../../api";
import { dateFr, montant, montantSigne, sensPerso } from "../../format";
import { node, report } from "../courtiers/commun";

const UNSORTED = "À classer";
/** What is not a spending, as the list says it. */
const KINDS: Partial<Record<BankOperation["kind"], string>> = { ASIDE: "Mis de côté", INNER: "Entre tes comptes", LEFT: "Pas une dépense" };

export interface LineOptions {
  /** To choose from. */
  categories: string[];
  /** Says the day on the line: the list is not sorted by day. */
  withDay?: boolean;
  /** Reads the page again, once something was chosen. */
  changed: () => Promise<void>;
}

export const monthName = (day: string): string => {
  const name = new Date(`${day}T12:00:00Z`).toLocaleDateString("fr-FR", { month: "long", year: "numeric", timeZone: "UTC" });
  return name[0].toUpperCase() + name.slice(1);
};

function choice(operation: BankOperation, { categories, changed }: LineOptions): HTMLElement {
  const select = node("select", operation.category === UNSORTED && operation.kind === "SPENT" ? "a-classer" : "");
  select.setAttribute("aria-label", `Catégorie de ${operation.label}`);
  select.title = "Ton choix vaut pour toutes les opérations de ce marchand";
  select.dataset.operation = operation.id;
  const said: BankSaid[] = [];
  const add = (text: string, what: BankSaid, selected = false) => {
    select.append(new Option(text, String(said.push(what) - 1), selected, selected));
  };
  const current = KINDS[operation.kind];
  // Chosen by nobody yet: the first line only says what it is.
  if (current && operation.kind !== "LEFT") add(current, { as: "AUTOMATIC" }, true);
  for (const name of categories) {
    const selected = operation.kind === "SPENT" && name === operation.category;
    if (name !== UNSORTED || selected) add(name, { as: "CATEGORY", name }, selected);
  }
  add("Pas une dépense", { as: "NOT_SPENT" }, operation.kind === "LEFT");
  if (operation.chosen) add("Comme la banque", { as: "AUTOMATIC" });
  select.addEventListener("change", () => {
    bankCategorise(operation.label, said[Number(select.value)])
      .then(changed)
      .then(() => {
        // The list was drawn again: who uses the keyboard stays where they were.
        const again = [...document.querySelectorAll<HTMLSelectElement>("select[data-operation]")];
        again.find((one) => one.dataset.operation === operation.id && one.offsetParent)?.focus({ preventScroll: true });
      })
      .catch(report);
  });
  return select;
}

export function operationLine(operation: BankOperation, options: LineOptions): HTMLElement {
  const row = node("li");
  const name = node("span", "nom", operation.label);
  if (operation.pending) name.append(" ", node("i", "attente", "En attente"));
  // What leaves is the ordinary case: only what comes in has a colour.
  const amount =
    operation.amount > 0
      ? node("span", `num ${sensPerso(operation.amount)}`, montantSigne(operation.amount))
      : node("span", "num", montant(operation.amount));
  row.append(name, amount);
  if (operation.amount < 0) row.append(choice(operation, options));
  else if (operation.category) row.append(node("small", "", operation.category));
  if (options.withDay) row.append(node("small", "date", dateFr(operation.day)));
  return row;
}
