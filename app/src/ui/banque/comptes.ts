// The page Comptes of a bank (PLAN-19, lot 180): how much is there, and what has just moved.
import { bankView, type BankAccountView, type BankView } from "../../api";
import { dateFr, estDiscret, montant, onDiscret, parisDay } from "../../format";
import { onThemeChange } from "../../theme";
import { createCurve } from "../assurance/courbe";
import { button, node } from "../courtiers/commun";
import { showBank } from "../entete";
import { monthName, operationLine } from "./operation";

/** Lines shown at first, and added each time more are asked. */
const SHOWN = 30;
const MORE = 60;

/** Without accents nor capitals, to search. */
const bare = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** `isOpen`: whether the bank is the connection on screen. */
export function createComptes(isOpen: () => boolean) {
  const root = document.querySelector<HTMLElement>("#comptesBanque")!;
  const curve = createCurve();
  const list = node("div", "operations-banque");
  const search = node("input", "filtre-banque");
  search.type = "search";
  search.placeholder = "Rechercher une opération";
  search.setAttribute("aria-label", search.placeholder);
  let view: BankView | null = null;
  /** The account shown, when there are several. */
  let chosen = "";
  let limit = SHOWN;
  /** What is on screen: the same reading is not drawn twice. */
  let drawn = "";

  const shown = (): BankAccountView | undefined =>
    view?.accounts.find((account) => account.id === chosen) ?? view?.accounts[0];

  function renderList(): void {
    const account = shown();
    if (!view || !account) return;
    const { categories } = view;
    const words = bare(search.value).split(/\s+/).filter(Boolean);
    const found = account.operations.filter((operation) => {
      const text = bare(`${operation.label} ${operation.category ?? ""}`);
      return words.every((word) => text.includes(word));
    });
    const now = Date.now() / 1000;
    const names = new Map([[parisDay(now), "Aujourd'hui"], [parisDay(now - 86_400), "Hier"]]);
    const parts: HTMLElement[] = [];
    let day = "", group: HTMLElement | null = null;
    for (const operation of found.slice(0, limit)) {
      if (operation.day !== day || group === null) {
        day = operation.day;
        group = node("ul");
        parts.push(node("h3", "", names.get(day) ?? dateFr(day)), group);
      }
      group.append(operationLine(operation, { categories, changed: refresh }));
    }
    if (!found.length) parts.push(node("p", "infos", words.length ? "Aucune opération trouvée." : "Aucune opération."));
    if (found.length > limit) {
      parts.push(
        button("Voir plus", "lien", () => {
          limit += MORE;
          renderList();
        }),
      );
    }
    list.replaceChildren(...parts);
  }

  function month(account: BankAccountView): HTMLElement {
    const side = node("aside", "mois-banque");
    const lines = node("ul");
    for (const [name, value] of [["Reçu", account.cameIn], ["Dépensé", account.spent]] as const) {
      const row = node("li");
      row.append(node("span", "", name), node("span", "num", montant(value, 0)));
      lines.append(row);
    }
    side.append(node("h2", "", monthName(account.day)), lines);
    return side;
  }

  function choice(accounts: BankAccountView[], open: BankAccountView): HTMLElement {
    const nav = node("nav", "choix-compte");
    nav.setAttribute("aria-label", "Mes comptes");
    for (const account of accounts) {
      const pick = button("", "", () => {
        chosen = account.id;
        limit = SHOWN;
        search.value = "";
        draw();
      });
      if (account === open) pick.setAttribute("aria-current", "true");
      pick.append(node("span", "", account.label), node("span", "num", montant(account.balance)));
      nav.append(pick);
    }
    return nav;
  }

  function drawCurve(account: BankAccountView): void {
    curve.element.hidden = account.curve.length < 2;
    if (curve.element.hidden) return curve.remove();
    if (estDiscret()) return curve.hide();
    curve.draw({ points: account.curve, statements: false, steps: true, name: `Solde de ${account.label} sur trois mois` });
  }

  function draw(): void {
    // A curve needs its width: the page is drawn when it is opened.
    if (!view || !root.offsetParent) return;
    drawn = JSON.stringify(view);
    const account = shown();
    if (!account) {
      curve.remove();
      root.replaceChildren(node("p", "infos", view.reading ? "Lecture de tes opérations…" : "Tes opérations n'ont pas encore été lues."));
      return;
    }
    const main = node("div", "principal-banque");
    const several = view.accounts.length > 1;
    if (several) main.append(choice(view.accounts, account));
    main.append(node("p", "infos", account.label), node("p", "solde num", montant(account.balance)), curve.element, search, list);
    root.replaceChildren(main, month(account));
    // The list may bring a scroll bar, and the curve fits the width that is left.
    renderList();
    drawCurve(account);
  }

  async function refresh(): Promise<void> {
    const next = await bankView();
    // Another broker was opened meanwhile.
    if (!isOpen()) return;
    view = next;
    showBank(next);
    // The state of the connections is told often: the page moves only when the accounts did.
    if (drawn !== JSON.stringify(next) || !root.firstChild) draw();
  }

  search.addEventListener("input", () => {
    limit = SHOWN;
    renderList();
  });
  const again = () => {
    if (view && isOpen()) showBank(view);
    drawn = "";
    draw();
  };
  onDiscret(again);
  onThemeChange(() => {
    const account = shown();
    if (account && root.offsetParent) drawCurve(account);
    else drawn = "";
  });

  return { refresh };
}
