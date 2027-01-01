// The first row of the window: one tab per broker, its menu, and the « + ». The order is the
// person's. A tab says the gain of the day of its own accounts, or what its connection waits for.
import { brokersDay, type ConnectionCard } from "../../api";
import { MASQUE, estDiscret, montant, montantSigne, sensPerso } from "../../format";
import { connectionsNow } from "../../marche";
import { remember } from "../../state";
import { cards, chosen, isBank, isInsurance } from "./choix";
import { button, dot, freshness, fromFile, isOld, moreName, node, removeConnection, removeName, removeText, report } from "./commun";
import { readingOf, reconnect, syncNow } from "./relance";

const EVERY_MS = 60_000;
/** The connections change in bursts while a synchronisation runs. */
const SOON_MS = 1_500;

export interface DayOfBroker {
  gain?: number;
  pct?: number;
  curve: { t: number; gain: number }[];
}

/** What a tab says instead of its gain, with its tone; null when there is nothing to do. */
function waiting(card: ConnectionCard): { text: string; tone: string } | null {
  if (readingOf(card) === "running") return { text: "Synchronisation…", tone: "eteint" };
  if (card.status === "CONNECTING") return { text: "Reconnexion…", tone: "eteint" };
  if (card.status === "ACTION_NEEDED") {
    return { text: card.action === "CODE" ? "Code demandé" : "Confirmation attendue", tone: "attend" };
  }
  if (card.status === "FAILING") return { text: "Synchro en échec", tone: "panne" };
  if (card.status === "DISCONNECTED") return { text: "Déconnecté", tone: "eteint" };
  if (fromFile(card) && isOld(card)) return { text: isInsurance(card) ? "Relevé ancien" : "Fichier ancien", tone: "attend" };
  return null;
}

export function createOnglets(
  dialog: { openAdd: () => void; openForm: (code: string) => void },
  onChoose: (connection: string) => void,
  /** The gains of the day were read again. */
  onDays: () => void,
) {
  const row = document.querySelector<HTMLElement>("#ongletsCourtiers")!;
  const rest = document.querySelector<HTMLButtonElement>("#ongletsReste")!;
  const add = document.querySelector<HTMLButtonElement>("#ongletAjout")!;
  const frame = document.querySelector<HTMLElement>(".cadre")!;

  let days = new Map<string, DayOfBroker>();
  /** The gain the bar shows, which the open tab repeats: the two never disagree. */
  let shown: { id: string; gain: number | undefined } | null = null;
  /** The tabs that have no room, in « +N ». */
  let left: string[] = [];
  let drawn = "";
  let dragged: string | null = null;

  // ---- The tabs ----

  const tabOf = (id: string) => row.querySelector<HTMLElement>(`[data-onglet="${CSS.escape(id)}"]`);

  /** The second line of a tab: what it waits for, else its gain of the day, never an invented 0 €. A contract of
   * insurance has no day: it says what it is worth. */
  function secondLine(card: ConnectionCard): HTMLElement {
    const wait = waiting(card);
    if (wait) return node("small", wait.tone, wait.text);
    if (isInsurance(card) || (isBank(card) && card.value !== undefined)) {
      return node("small", "num", estDiscret() ? `${MASQUE} €` : card.value === undefined ? "—" : montant(card.value, 0));
    }
    // Until its first reading, or in discreet mode.
    if (isBank(card)) return node("small", "eteint", "Connecté");
    const gain = shown?.id === card.id ? shown.gain : days.get(card.id)?.gain;
    if (gain === undefined) return node("small", "eteint", "—");
    return node("small", `num ${sensPerso(gain)}`, estDiscret() ? `${MASQUE} €` : montantSigne(gain));
  }

  function tab(card: ConnectionCard, open: boolean): HTMLElement {
    const box = node("div", "onglet-c");
    box.dataset.onglet = card.id;
    box.draggable = true;
    box.classList.toggle("actif", open);
    box.classList.toggle("deco", card.status === "DISCONNECTED");
    const go = button("", "aller", () => {
      closeMenu();
      onChoose(card.id);
    });
    if (open) go.setAttribute("aria-current", "true");
    const words = node("span");
    words.append(node("b", "", card.label), secondLine(card));
    go.append(dot(card.broker, card.brokerName, card.colour), words);
    box.append(go);
    if (open) {
      const more = button("⋯", "plus", () => openMenu(card.id));
      more.setAttribute("aria-label", `Actions pour ${card.label}`);
      more.setAttribute("aria-haspopup", "menu");
      box.append(more);
    }
    return box;
  }

  function render(): void {
    if (dragged !== null) return;
    const all = cards();
    const current = chosen()?.id;
    // The figures move often: the tabs stay in place then, with the mouse and the keyboard on them.
    const key = JSON.stringify([current, all.map((card) => [card.id, card.label, card.colour, card.status])]);
    if (key === drawn) {
      for (const card of all) tabOf(card.id)?.querySelector("small")?.replaceWith(secondLine(card));
    } else {
      drawn = key;
      const focused = row.contains(document.activeElement);
      row.replaceChildren(...all.map((card) => tab(card, card.id === current)));
      if (focused && current) tabOf(current)?.querySelector<HTMLElement>(".aller")?.focus();
    }
    for (const card of all) {
      const go = tabOf(card.id)?.querySelector<HTMLElement>(".aller");
      if (go) go.title = `${card.label} · ${freshness(card)}`;
    }
    const known = connectionsNow() !== null;
    add.hidden = !known || all.length === 0;
    document.body.classList.toggle("sans-courtier", known && all.length === 0);
    fit();
  }

  /** Without room for every tab, the closed ones lose their name, then the last ones their place. */
  function fit(): void {
    const tabs = [...row.children] as HTMLElement[];
    const over = () => row.scrollWidth > row.clientWidth + 1;
    row.classList.remove("serre");
    for (const one of tabs) one.hidden = false;
    rest.hidden = true;
    left = [];
    if (over()) row.classList.add("serre");
    if (over()) {
      rest.hidden = false;
      rest.textContent = `+${tabs.length} ▾`;
      for (const one of [...tabs].reverse()) {
        if (!over()) break;
        if (one.classList.contains("actif")) continue;
        one.hidden = true;
        left.unshift(one.dataset.onglet!);
      }
      rest.textContent = `+${left.length} ▾`;
      rest.setAttribute("aria-label", `${left.length} autres courtiers`);
    }
  }

  function move(id: string, to: number): void {
    const order = cards().map((card) => card.id).filter((one) => one !== id);
    order.splice(to, 0, id);
    remember("ordreCourtiers", order);
    render();
  }

  // ---- The menus ----

  let menu: HTMLElement | null = null;
  let menuOf = "";
  /** Where the keyboard goes back to once the menu is closed. */
  let menuFrom: HTMLElement | null = null;

  /** Tells whether it was open. */
  function closeMenu(): boolean {
    if (!menu) return false;
    const inside = menu.contains(document.activeElement);
    menu.remove();
    menu = null;
    menuOf = "";
    if (inside) menuFrom?.focus();
    return true;
  }

  function place(key: string, under: HTMLElement, parts: (HTMLElement | null)[]): void {
    closeMenu();
    menu = node("div", "menu-c");
    menu.setAttribute("role", "menu");
    menu.append(...parts.filter((part) => part !== null));
    menuOf = key;
    menuFrom = under.matches("button") ? under : under.querySelector("button");
    frame.append(menu);
    const at = Math.min(under.getBoundingClientRect().left, window.innerWidth - menu.offsetWidth - 8);
    menu.style.left = `${Math.max(8, at)}px`;
    menu.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  }

  function item(label: string, run: () => void, disabled = false, tone = ""): HTMLButtonElement {
    const created = button(label, tone, () => {
      closeMenu();
      run();
    });
    created.setAttribute("role", "menuitem");
    created.disabled = disabled;
    return created;
  }

  function info(...lines: string[]): HTMLElement {
    const text = node("p", "info");
    lines.filter(Boolean).forEach((line, i) => text.append(...(i ? [node("br")] : []), line));
    return text;
  }

  /** What there is to do about the connection now, the most useful first. */
  function mainActions(card: ConnectionCard): HTMLElement[] {
    const form = () => dialog.openForm(card.broker);
    if (fromFile(card)) return [item(moreName(card), form)];
    if (card.status === "DISCONNECTED") return [item("Se connecter", form)];
    const again = item("Se reconnecter", () => void reconnect(card, dialog.openForm));
    if (card.status === "ACTION_NEEDED") {
      return card.action === "CODE" ? [item("Saisir le code", form), again] : [again];
    }
    if (card.status === "CONNECTING") return [again];
    const running = readingOf(card) === "running";
    const sync = item(running ? "Synchronisation…" : "Synchroniser maintenant", () => void syncNow(card), running);
    // Its password is not kept: nothing but the form opens its session again.
    return [sync, isBank(card) ? item("Choisir les comptes", form) : again];
  }

  function openMenu(id: string): void {
    if (menuOf === id) {
      closeMenu();
      return;
    }
    const all = cards();
    const at = all.findIndex((card) => card.id === id);
    const card = all[at];
    const under = tabOf(id);
    if (!card || !under) return;
    const gone = card.status === "DISCONNECTED";
    place(id, under, [
      info(card.accounts.join(", "), freshness(card), card.failure?.reason ?? ""),
      ...mainActions(card),
      node("hr"),
      item("Déplacer l'onglet à gauche", () => move(id, at - 1), at === 0),
      item("Déplacer l'onglet à droite", () => move(id, at + 1), at === all.length - 1),
      gone ? null : node("hr"),
      gone ? null : item(`${removeName(card)}…`, () => confirm(card), false, "rouge"),
    ]);
  }

  function confirm(card: ConnectionCard): void {
    const under = tabOf(card.id);
    if (!under) return;
    const actions = node("div", "actions-dialogue");
    actions.append(
      item("Annuler", () => {}, false, "secondaire petit"),
      item(fromFile(card) ? "Retirer" : "Déconnecter", () => void remove(card), false, "danger"),
    );
    place(`${card.id}?`, under, [info(removeText(card)), actions]);
  }

  /** The tab of a broker read in a file leaves with its data: the one on its left opens then. */
  async function remove(card: ConnectionCard): Promise<void> {
    const all = cards();
    const at = all.findIndex((one) => one.id === card.id);
    const next = all[at - 1] ?? all[at + 1];
    const open = chosen()?.id === card.id;
    await removeConnection(card);
    if (open && next && !cards().some((one) => one.id === card.id)) onChoose(next.id);
  }

  rest.addEventListener("click", () => {
    if (menuOf === "+") {
      closeMenu();
      return;
    }
    const lines = left.flatMap((id) => {
      const card = cards().find((one) => one.id === id);
      if (!card) return [];
      const line = item("", () => onChoose(id));
      line.append(dot(card.broker, card.brokerName, card.colour), node("span", "", card.label), secondLine(card));
      return [line];
    });
    place("+", rest, lines);
  });
  add.addEventListener("click", () => {
    closeMenu();
    dialog.openAdd();
  });
  row.addEventListener("contextmenu", (event) => {
    const id = (event.target as Element).closest<HTMLElement>("[data-onglet]")?.dataset.onglet;
    if (!id) return;
    event.preventDefault();
    closeMenu();
    openMenu(id);
  });
  document.addEventListener("click", (event) => {
    // The menu clicked may have made way for another one, « Déconnecter… » for its confirmation.
    const inside = event
      .composedPath()
      .some((one) => one === row || one === rest || (one instanceof Element && one.classList.contains("menu-c")));
    if (!inside) closeMenu();
  });
  frame.addEventListener("keydown", (event) => {
    if (!menu || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
    event.preventDefault();
    const lines = [...menu.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const at = lines.indexOf(document.activeElement as HTMLElement) + (event.key === "ArrowDown" ? 1 : -1);
    lines[(at + lines.length) % lines.length]?.focus();
  });

  // ---- Dragging a tab ----

  const under = (event: DragEvent) => (event.target as Element).closest<HTMLElement>("[data-onglet]");
  const unmark = () => row.querySelectorAll(".cible").forEach((one) => one.classList.remove("cible", "apres"));
  /** Dropped on the right half of a tab, it goes after it. */
  function after(event: DragEvent, over: HTMLElement): boolean {
    const box = over.getBoundingClientRect();
    return event.clientX > box.left + box.width / 2;
  }
  row.addEventListener("dragstart", (event) => {
    closeMenu();
    dragged = under(event)?.dataset.onglet ?? null;
    event.dataTransfer?.setData("text/plain", dragged ?? "");
  });
  row.addEventListener("dragover", (event) => {
    const over = under(event);
    unmark();
    if (dragged === null || !over) return;
    event.preventDefault();
    if (over.dataset.onglet === dragged) return;
    over.classList.add("cible");
    over.classList.toggle("apres", after(event, over));
  });
  row.addEventListener("drop", (event) => {
    const over = under(event);
    const id = dragged;
    dragged = null;
    unmark();
    if (id === null || !over) return;
    event.preventDefault();
    const target = over.dataset.onglet!;
    if (target === id) return;
    const others = cards().map((card) => card.id).filter((one) => one !== id);
    move(id, others.indexOf(target) + (after(event, over) ? 1 : 0));
  });
  row.addEventListener("dragend", () => {
    dragged = null;
    unmark();
    render();
  });

  // ---- The gains of the day ----

  let reading = false;
  async function read(): Promise<void> {
    if (reading) return;
    reading = true;
    try {
      const found = await brokersDay();
      days = new Map(found.map((day) => [day.connection, day]));
      render();
      onDays();
    } catch (error) {
      report(error);
    } finally {
      reading = false;
    }
  }
  let soon: number | undefined;
  setInterval(() => void read(), EVERY_MS);
  void read();

  // The room changes with the window, and with what stands beside the tabs.
  new ResizeObserver(() => fit()).observe(frame);

  return {
    render,
    closeMenu,
    /** The connections were read again: their gains may have changed too. */
    readSoon(): void {
      window.clearTimeout(soon);
      soon = window.setTimeout(() => void read(), SOON_MS);
    },
    dayOf: (id: string): DayOfBroker | undefined => days.get(id),
    /** The gain of the day the bar shows for the broker open. */
    showGain(id: string, gain: number | undefined): void {
      shown = { id, gain };
      const card = cards().find((one) => one.id === id);
      if (card) tabOf(id)?.querySelector("small")?.replaceWith(secondLine(card));
    },
    /** The next broker, or the one before; the row is a ring. */
    step(by: 1 | -1): void {
      const all = cards();
      if (all.length < 2) return;
      const at = all.findIndex((card) => card.id === chosen()?.id);
      closeMenu();
      onChoose(all[(at + by + all.length) % all.length].id);
    },
  };
}
