// The allocation of the Bilan against a target set by the user (PLAN-6 § 5.3). The gaps are told
// in points and in euros: « au-dessus » or « en dessous » of the target, never what to buy or sell.
import {
  allocationTarget,
  allocationTargetSave,
  errorText,
  type AccountKind,
  type AllocationAxis,
  type Scope,
  type TargetView,
  brokerNow,
} from "../api";
import { dateFr, estDiscret, MASQUE, montant, onDiscret, parisDay } from "../format";

const AXIS_NAMES: Record<AllocationAxis, string> = { account: "Compte", kind: "Type", sector: "Secteur", country: "Pays" };
export const GAP_NOTE = "« Au-dessus » et « en dessous » de ta cible décrivent un écart. Vigie ne propose aucun montant à acheter ni à vendre.";

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

const one = (value: number) => value.toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
/** A share of the user's portfolio: hidden in discreet mode with the amounts. */
const share = (value: number) => (estDiscret() ? `${MASQUE} %` : `${one(value)} %`);
export const points = (value: number) =>
  estDiscret() ? `${MASQUE} pts` : `${value > 0.05 ? "+" : value < -0.05 ? "−" : ""}${one(Math.abs(value))} pts`;
const euros = (value: number) => (estDiscret() ? montant(value, 0) : `${value >= 0 ? "+ " : "− "}${montant(Math.abs(value), 0)}`);
export const side = (gap: number) =>
  Math.abs(gap) < 0.05 ? "sur ta cible" : gap > 0 ? "au-dessus de ta cible" : "en dessous de ta cible";

export function createTargetPanel(host: HTMLElement) {
  let scope: Scope = "ALL";
  let axis: AllocationAxis = "account";
  let found: TargetView | null = null;
  let editing = false;
  let ticket = 0;

  const warning = node("div", "avert-frais");
  const table = node("table", "donnees cible-table");
  const actions = node("div", "cible-actions");
  const edit = node("button", "bouton", "Modifier ma cible");
  edit.type = "button";
  const cancel = node("button", "bouton", "Annuler");
  cancel.type = "button";
  const sum = node("span", "somme-cible");
  const saved = node("span", "tres-discret");
  const error = node("p", "erreur-frais");
  actions.append(edit, cancel, sum, saved);
  host.append(warning, table, actions, error, node("p", "aide", GAP_NOTE));

  const inputs = new Map<string, HTMLInputElement>();

  function readInputs(): { label: string; pct: number }[] {
    return [...inputs.entries()]
      .map(([label, input]) => ({ label, pct: Number(input.value.replace(",", ".") || "0") }))
      .filter((row) => row.label.trim() !== "");
  }

  function showSum(): void {
    if (!editing) {
      sum.textContent = "";
      return;
    }
    const total = readInputs().reduce((all, row) => all + (Number.isFinite(row.pct) ? row.pct : NaN), 0);
    sum.textContent = `Somme : ${Number.isFinite(total) ? one(total) : "?"} % (doit faire 100 %)`;
    sum.classList.toggle("ko", Math.abs(total - 100) > 0.005 || !Number.isFinite(total));
  }

  function render(): void {
    error.hidden = true;
    if (!found) return;
    const { comparison } = found;
    const coverage = comparison.coverage;
    warning.hidden = coverage >= 0.999 || comparison.total === 0;
    warning.textContent =
      `${one(coverage * 100)} % de la valeur est ventilée à travers les ETF. Le reste figure à part et n'entre dans aucune cible.` +
      (coverage < 0.7 ? " Couverture faible : les écarts sont peu fiables." : "");
    const head = node("tr");
    for (const [text, className] of [
      [AXIS_NAMES[axis], ""],
      ["Réel", ""],
      ["Ma cible", ""],
      ["Réel et cible", "g"],
      ["Écart", ""],
      ["Écart en €", ""],
      ["", "g"],
    ]) {
      head.append(node("th", className, text));
    }
    const thead = node("thead");
    thead.append(head);
    const body = node("tbody");
    inputs.clear();
    if (!comparison.rows.length) {
      const empty = node("tr");
      const cell = node("td", "", "Rien dans ce périmètre.");
      cell.colSpan = 7;
      empty.append(cell);
      body.append(empty);
    }
    const hasTarget = !!found.saved;
    for (const row of comparison.rows) {
      const tr = node("tr", row.outside ? "inconnu" : "");
      const bar = node("div", "barre-cible saisie-perso");
      const filled = node("i");
      filled.style.width = `${Math.min(100, row.pct)}%`;
      bar.append(filled);
      if (row.target !== undefined) {
        const mark = node("b");
        mark.style.left = `${Math.min(100, row.target)}%`;
        bar.append(mark);
      }
      const barCell = node("td", "g");
      barCell.append(bar);
      let targetCell: HTMLElement;
      if (row.outside) targetCell = node("td", "num", "—");
      else if (editing) {
        targetCell = node("td", "num");
        const input = node("input", "pct-cible");
        input.inputMode = "decimal";
        input.value = row.target === undefined ? "" : String(row.target).replace(".", ",");
        input.setAttribute("aria-label", `Cible pour ${row.label}`);
        input.addEventListener("input", showSum);
        inputs.set(row.label, input);
        targetCell.append(input);
      } else targetCell = node("td", "num", row.target === undefined ? "—" : `${one(row.target)} %`);
      tr.append(node("td", "", row.label), node("td", "num", share(row.pct)), targetCell, barCell);
      if (row.outside) {
        const rest = node("td", "g", "hors cible");
        rest.colSpan = 3;
        tr.append(rest);
      } else if (row.gapPts !== undefined && row.gapEur !== undefined) {
        tr.append(
          node("td", "num", points(row.gapPts)),
          node("td", "num", euros(row.gapEur)),
          node("td", "g tres-discret", side(row.gapPts)),
        );
      } else {
        tr.append(node("td", "num", "—"), node("td", "num", "—"), node("td", "g"));
      }
      body.append(tr);
    }
    if (editing) {
      // « Autre » gathers what the target does not name.
      if (!inputs.has("Autre")) {
        const tr = node("tr");
        const cell = node("td", "num");
        const input = node("input", "pct-cible");
        input.inputMode = "decimal";
        input.placeholder = "0";
        input.setAttribute("aria-label", "Cible pour Autre");
        input.addEventListener("input", showSum);
        inputs.set("Autre", input);
        cell.append(input);
        const help = node("td", "g tres-discret", "ce que ta cible ne nomme pas");
        help.colSpan = 4;
        tr.append(node("td", "", "Autre"), node("td"), cell, help);
        body.append(tr);
      }
    }
    table.replaceChildren(thead, body);
    edit.textContent = editing ? "Enregistrer ma cible" : hasTarget ? "Modifier ma cible" : "Fixer ma cible";
    cancel.hidden = !editing;
    saved.textContent = found.saved
      ? `Cible du ${dateFr(parisDay(found.saved.savedAt))} · révision ${found.saved.revision}`
      : "Aucune cible pour cet axe et ce périmètre.";
    showSum();
  }

  async function load(): Promise<void> {
    const mine = ++ticket;
    const result = await allocationTarget(scope, axis);
    if (mine !== ticket) return;
    found = result;
    render();
  }

  function fail(problem: unknown): void {
    error.hidden = false;
    error.textContent = errorText(problem);
  }

  edit.addEventListener("click", () => {
    if (!editing) {
      editing = true;
      render();
      inputs.values().next().value?.focus();
      return;
    }
    const rows = readInputs().filter((row) => row.pct > 0 || found?.saved?.rows.some((kept) => kept.label === row.label));
    if (rows.some((row) => !Number.isFinite(row.pct))) {
      fail("Un poids n'est pas lisible.");
      return;
    }
    allocationTargetSave(scope, axis, rows, found?.saved?.revision ?? null)
      .then(() => {
        kept.clear();
        editing = false;
        return load();
      })
      .catch(fail);
  });
  cancel.addEventListener("click", () => {
    editing = false;
    render();
  });
  host.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && editing) {
      editing = false;
      render();
    }
  });
  onDiscret(render);

  let broker = brokerNow();
  return {
    async show(nextScope: Scope, nextAxis: AllocationAxis): Promise<void> {
      if (nextScope !== scope || nextAxis !== axis || broker !== brokerNow()) editing = false;
      broker = brokerNow();
      scope = nextScope;
      axis = nextAxis;
      await load().catch(fail);
    },
  };
}

const KIND_LABELS: Record<string, string> = { STOCK: "Actions", ETF: "ETF et fonds", CRYPTO: "Crypto-monnaies" };
const ACCOUNT_LABELS: Record<AccountKind, string> = { PEA: "PEA", CTO: "CTO", CRYPTO: "Crypto" };

export interface TargetGap {
  axis: string;
  label: string;
  before: number;
  after: number;
}

/**
 * The gap to the targets of all the accounts, by type and by account, before and after an
 * operation of `delta` euros on a line (PLAN-6 § 5.3). Cash stays out, as in the target.
 * Nothing when no target is set.
 */
/** The simulator asks at every move of its slider: the targets are read again after a minute. */
const kept = new Map<string, { at: number; view: Promise<TargetView> }>();
function allTargets(axis: AllocationAxis): Promise<TargetView> {
  const key = `${brokerNow()}|${axis}`;
  const found = kept.get(key);
  if (found && Date.now() - found.at < 60_000) return found.view;
  const view = allocationTarget("ALL", axis);
  kept.set(key, { at: Date.now(), view });
  view.catch(() => kept.delete(key));
  return view;
}

export async function targetGaps(kind: string, account: AccountKind | undefined, delta: number): Promise<TargetGap[]> {
  const asked: [AllocationAxis, string | undefined][] = [
    ["kind", KIND_LABELS[kind]],
    ["account", account ? ACCOUNT_LABELS[account] : undefined],
  ];
  const gaps: TargetGap[] = [];
  for (const [axis, label] of asked) {
    if (!label) continue;
    const found = await allTargets(axis);
    const wanted = found.saved?.rows.find((row) => row.label === label);
    const total = found.comparison.total;
    if (!wanted || total <= 0) continue;
    const value = found.comparison.rows.find((row) => row.label === label)?.value ?? 0;
    const afterTotal = Math.max(0, total + delta);
    gaps.push({
      axis: AXIS_NAMES[axis],
      label,
      before: (value / total) * 100 - wanted.pct,
      after: afterTotal > 0 ? (Math.max(0, value + delta) / afterTotal) * 100 - wanted.pct : -wanted.pct,
    });
  }
  return gaps;
}
