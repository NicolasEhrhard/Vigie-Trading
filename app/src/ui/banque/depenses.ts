// The page Dépenses of a bank (PLAN-19, lot 181): is this month more than usual, and on what.
import { bankSpending, type BankSpending } from "../../api";
import { estDiscret, montant, montantSigne, onDiscret } from "../../format";
import { onThemeChange } from "../../theme";
import { createCurve } from "../assurance/courbe";
import { button, node, report } from "../courtiers/commun";
import { monthName, operationLine } from "./operation";

/** The largest ones, shown while no category is open. */
const LARGEST = 12;
/** Under these, a difference says nothing. */
const SAME_TOTAL = 10;
const SAME_SHARE = 5;

/** `isOpen`: whether the bank is the connection on screen. */
export function createDepenses(isOpen: () => boolean) {
  const root = document.querySelector<HTMLElement>("#depensesBanque")!;
  const curve = createCurve();
  let view: BankSpending | null = null;
  /** The month asked; the latest one while it is null, so that a new month comes by itself. */
  let month: string | null = null;
  let category: string | null = null;
  /** What is on screen: the same reading is not drawn twice. */
  let drawn = "";
  /** The last request: a slower one before it is dropped. */
  let asked = 0;

  function move(to: string | undefined, label: string, sign: string): HTMLElement {
    const step = button(sign, "", () => {
      month = to ?? null;
      refresh().catch(report);
    });
    step.setAttribute("aria-label", label);
    step.disabled = to === undefined;
    return step;
  }

  function months(shown: BankSpending): HTMLElement {
    const bar = node("div", "choix-mois");
    bar.append(move(shown.previous, "Mois précédent", "‹"), node("h2", "", monthName(shown.month)), move(shown.next, "Mois suivant", "›"));
    return bar;
  }

  function compared({ total, usual, running, until }: BankSpending): string {
    if (usual === undefined) return "Pas de comparaison : les trois mois d'avant ne sont pas tous connus.";
    // More or less would already say something of it.
    if (estDiscret()) return "";
    const by = running ? ` au ${until === 1 ? "1er" : until}` : "";
    const gap = total - usual;
    if (Math.abs(gap) < SAME_TOTAL) return `Comme d'habitude${by}`;
    return `${montant(Math.abs(gap), 0)} de ${gap < 0 ? "moins" : "plus"} que d'habitude${by}`;
  }

  function legend(...parts: [mark: string, text: string][]): HTMLElement {
    const line = node("p", "legende-banque");
    for (const [mark, text] of parts) {
      const part = node("span");
      part.append(node("i", mark), text);
      line.append(part);
    }
    return line;
  }

  function shares({ shares }: BankSpending): HTMLElement {
    const list = node("ul", "categories-banque");
    const highest = Math.max(1, ...shares.flatMap((share) => [share.amount, share.usual ?? 0]));
    for (const share of shares) {
      const open = button("", "", () => {
        category = category === share.category ? null : share.category;
        draw();
        const again = [...root.querySelectorAll<HTMLElement>(".categories-banque button")];
        again.find((one) => one.dataset.categorie === share.category)?.focus({ preventScroll: true });
      });
      open.dataset.categorie = share.category;
      open.setAttribute("aria-pressed", String(share.category === category));
      const bar = node("span", "barre");
      // A bar would already say something of the amounts.
      bar.style.visibility = estDiscret() ? "hidden" : "";
      const filled = node("i");
      filled.style.width = `${(share.amount / highest) * 100}%`;
      bar.append(filled);
      let gap = "";
      if (share.usual !== undefined) {
        const usual = node("u");
        usual.style.left = `${(share.usual / highest) * 100}%`;
        bar.append(usual);
        if (Math.abs(share.amount - share.usual) >= SAME_SHARE) gap = montantSigne(share.amount - share.usual, 0);
      }
      open.append(node("span", "", share.category), bar, node("span", "num", montant(share.amount, 0)), node("span", "num ecart", gap));
      const row = node("li");
      row.append(open);
      list.append(row);
    }
    return list;
  }

  function side({ operations, categories }: BankSpending): HTMLElement {
    const aside = node("aside", "operations-banque");
    const lines = node("ul");
    const shown = category
      ? operations.filter((operation) => operation.category === category).sort((a, b) => b.day.localeCompare(a.day))
      : [...operations].sort((a, b) => a.amount - b.amount).slice(0, LARGEST);
    for (const operation of shown) lines.append(operationLine(operation, { categories, withDay: true, changed: refresh }));
    aside.append(node("h2", "", category ?? "Les plus grosses"), lines);
    return aside;
  }

  function drawCurve(shown: BankSpending): void {
    const at = (values: number[]) => values.map((value, index) => ({ day: `${shown.month.slice(0, 8)}${String(index + 1).padStart(2, "0")}`, value }));
    const usual = at(shown.usualCurve);
    // On the first day of a month, only the usual one is a line.
    curve.element.hidden = shown.curve.length < 2 && usual.length < 2;
    if (curve.element.hidden) return curve.remove();
    if (estDiscret()) return curve.hide();
    curve.draw({ points: at(shown.curve), usual, statements: false, name: `Dépenses cumulées, ${monthName(shown.month)}` });
  }

  function draw(): void {
    if (!root.offsetParent) return;
    drawn = JSON.stringify(view);
    if (!view) {
      curve.remove();
      root.replaceChildren(node("p", "infos", "Tes opérations n'ont pas encore été lues."));
      return;
    }
    const shown = view;
    if (!shown.shares.some((share) => share.category === category)) category = null;
    const main = node("div", "principal-banque");
    main.append(months(shown), node("p", "solde num", montant(shown.total, 0)), node("p", "infos", compared(shown)));
    if (shown.usualCurve.length && !estDiscret()) main.append(legend(["", "Ce mois"], ["usuel", "D'habitude"]));
    main.append(curve.element);
    if (shown.shares.length) main.append(shares(shown));
    else main.append(node("p", "infos", "Aucune dépense ce mois-ci."));
    if (shown.usual !== undefined && shown.shares.length && !estDiscret()) main.append(legend(["trait", `D'habitude${shown.running ? ` au ${shown.until === 1 ? "1er" : shown.until}` : ""}`]));
    root.replaceChildren(main, ...(shown.operations.length ? [side(shown)] : []));
    drawCurve(shown);
  }

  async function refresh(): Promise<void> {
    // Read again when the page is opened.
    if (!root.offsetParent) return;
    const request = ++asked;
    const next = await bankSpending(month);
    if (request !== asked || !isOpen()) return;
    view = next;
    if (!next || next.running) month = null;
    if (drawn !== JSON.stringify(next) || !root.firstChild) draw();
  }

  onDiscret(draw);
  onThemeChange(() => {
    if (view && root.offsetParent) drawCurve(view);
    else drawn = "";
  });

  return { refresh };
}
