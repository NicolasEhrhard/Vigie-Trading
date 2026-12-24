// The screen of Marchés for a broker of leveraged accounts (PLAN-12 D11 and D12): the list of its
// positions on the left, their chart in the middle (the one of the cash brokers), and on the
// right what each account is worth. One line per position: two on a market are not merged, and
// two accounts are never added.
import {
  leverageChartData,
  type Instrument,
  type LeverageAccount,
  type LeveragePeriods,
  type LeveragePosition,
  type LeverageView,
} from "../../api";
import { dateFr, estDiscret, niveau, nombre, parisDay, pct, qte, sens, sensPerso } from "../../format";
import type { ChartFeed } from "../chartView";
import { KIND, moment, money, node } from "../connexions/levier";

interface Held {
  account: LeverageAccount;
  position: LeveragePosition;
}

const keyOf = (account: LeverageAccount, position: LeveragePosition) => `${account.id}|${position.dealId}`;
const side = (position: LeveragePosition) => (position.side === "BUY" ? "Achat" : "Vente");
/** « Achat · 2 »: the size as the broker gives it, whatever it counts. */
const sized = (position: LeveragePosition) => `${side(position)} · ${qte(position.size)}`;

export function createLeverageMarkets(onSelect: (key: string) => void) {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const list = find("#listeLevier");
  const panel = find("#perfLevier");

  let connection = "";
  let accounts: LeverageAccount[] = [];
  let periods: LeveragePeriods[] = [];
  let selected: string | null = null;
  /** The position whose chart was asked. */
  let asked: string | null = null;
  /** The kind of account shown; `ALL` for each one, one under the other. */
  let kind = "ALL";

  const shownAccounts = () => accounts.filter((account) => kind === "ALL" || account.kind === kind);
  const held = (): Held[] =>
    shownAccounts().flatMap((account) => account.positions.map((position) => ({ account, position })));
  const heldOf = (key: string): Held | undefined =>
    accounts
      .flatMap((account) => account.positions.map((position) => ({ account, position })))
      .find(({ account, position }) => keyOf(account, position) === key);

  function row({ account, position }: Held): HTMLLIElement {
    const key = keyOf(account, position);
    const line = node("button", `ligne-titre${position.closed ? " fermee" : ""}`);
    line.type = "button";
    line.title = position.name;
    line.setAttribute("aria-current", String(key === selected));
    const names = node("span", "noms");
    names.append(node("div", "n", position.name), node("div", "p", `${sized(position)} · ${niveau(position.openLevel)}`));
    const quote = node("span", "droite num");
    quote.append(
      node("div", "", position.price === undefined ? "—" : niveau(position.price)),
      node(
        "div",
        position.dayChange === undefined ? "" : position.closed ? "tres-discret" : sens(position.dayChange),
        position.dayChange === undefined ? "" : pct(position.dayChange),
      ),
    );
    // The place of the small curve of the other brokers, left empty: a market has none here.
    line.append(names, node("canvas"), node("span", "ferme", "Fermé"), quote);
    line.addEventListener("click", () => onSelect(key));
    const item = node("li");
    item.append(line);
    return item;
  }

  function renderList(): void {
    const scroll = list.scrollTop;
    const items: HTMLElement[] = [];
    for (const account of shownAccounts()) {
      if (!account.positions.length) continue;
      items.push(node("li", "groupe", account.label));
      items.push(...account.positions.map((position) => row({ account, position })));
    }
    if (!items.length) items.push(node("li", "discret aucune-position", "Aucune position ouverte."));
    list.replaceChildren(...items);
    list.scrollTop = scroll;
  }

  /** The kinds of accounts to choose between, when there is more than one. */
  function filters(): HTMLElement | null {
    const kinds = [...new Set(accounts.map((account) => account.kind))];
    if (kinds.length < 2) return null;
    const segments = node("div", "segments");
    for (const value of ["ALL", ...kinds]) {
      const button = node("button", "", value === "ALL" ? "Tous" : (KIND[value] ?? value));
      button.type = "button";
      button.setAttribute("aria-pressed", String(value === kind));
      button.addEventListener("click", () => {
        kind = value;
        render();
        const first = held()[0];
        if (first && !held().some(({ account, position }) => keyOf(account, position) === selected)) {
          onSelect(keyOf(first.account, first.position));
        }
      });
      segments.append(button);
    }
    return segments;
  }

  function figures(rows: [string, string, string?][]): HTMLElement {
    const created = node("ul", "periodes comptes");
    for (const [label, value, tone] of rows) {
      const line = node("li");
      line.append(node("span", "", label), node("span", `num ${tone ?? ""}`, value));
      created.append(line);
    }
    return created;
  }

  function accountNodes(account: LeverageAccount): HTMLElement[] {
    const nodes: HTMLElement[] = [];
    if (accounts.length > 1) nodes.push(node("h3", "compte-nom", `${account.label} · ${account.currency}`));
    if (account.capital === undefined) {
      nodes.push(node("p", "discret note-levier", "Ce compte n'a pas encore été lu."));
      return nodes;
    }
    const currency = account.currency;
    const own = periods.find((one) => one.accountId === account.id);
    const gains: [string, string, string?][] = [];
    for (const [label, period] of [["Cette semaine", own?.week], ["Ce mois-ci", own?.month]] as const) {
      if (!period) continue;
      const share = period.pct === undefined || estDiscret() ? "" : ` (${pct(period.pct)})`;
      gains.push([label, `${money(period.gain, currency, true)}${share}`, sensPerso(period.gain)]);
    }
    if (gains.length) nodes.push(figures(gains));

    nodes.push(
      figures([
        ["Capital", money(account.capital, currency)],
        ["Gains en cours", money(account.runningGain ?? 0, currency, true), sensPerso(account.runningGain ?? 0)],
        ["Marge utilisée", money(account.margin ?? 0, currency)],
      ]),
    );
    if (account.capital > 0 && account.margin !== undefined && !estDiscret()) {
      const gauge = node("div", "jauge-marge");
      const share = Math.min(100, (account.margin / account.capital) * 100);
      gauge.title = `Marge utilisée : ${nombre(share, 0)} % du capital`;
      const fill = node("i");
      fill.style.width = `${share}%`;
      gauge.append(fill);
      nodes.push(gauge);
    }
    nodes.push(
      figures([
        ["Disponible", money(account.available ?? 0, currency)],
        ["Exposition", account.exposure === undefined ? "—" : money(account.exposure, currency)],
        ["Levier", account.leverage === undefined ? "—" : `× ${nombre(account.leverage)}`],
      ]),
      node("p", "discret note-levier", "L'exposition n'est pas ton argent."),
    );
    if (account.exposure === undefined && account.positions.length > 0) {
      nodes.push(
        node(
          "p",
          "discret note-levier",
          "L'exposition et le levier attendent un cours pour chaque position, toutes dans la devise du compte : Vigie ne convertit pas de devise ici.",
        ),
      );
    }
    if (account.gainsAgree === false) {
      nodes.push(
        node(
          "p",
          "alerte-levier",
          "Le gain que Vigie calcule pour les positions ne retombe pas sur celui d'IG. Les chiffres du compte sont ceux d'IG ; l'écart est écrit dans le journal.",
        ),
      );
    }
    if (account.asOf !== undefined) nodes.push(node("p", "discret note-levier", `Lu le ${moment(account.asOf)}`));
    return nodes;
  }

  function positionsTable(): HTMLElement[] {
    const rows = held();
    if (!rows.length) return [];
    const table = node("table");
    const head = node("thead");
    const titles = node("tr");
    titles.append(node("th", "", "Marché"), node("th", "", "Gain"));
    head.append(titles);
    const body = node("tbody");
    for (const { position } of rows) {
      const line = node("tr");
      const name = node("td", "", position.name);
      name.append(node("span", "qte", sized(position)));
      const gain = node(
        "td",
        `num ${position.gain === undefined ? "" : sensPerso(position.gain)}`,
        position.gain === undefined ? "—" : money(position.gain, position.currency, true),
      );
      line.append(name, gain);
      body.append(line);
    }
    table.id = "positionsLevier";
    table.append(head, body);
    return [node("h2", "", "Positions"), table];
  }

  function render(): void {
    renderList();
    const choice = filters();
    const content = shownAccounts().flatMap(accountNodes);
    if (!accounts.length) content.push(node("p", "discret note-levier", "Aucun compte n'a encore été lu."));
    panel.replaceChildren(...(choice ? [choice] : []), ...content, ...positionsTable());
  }

  function instrumentOf({ account, position }: Held): Instrument {
    const gain = position.gain;
    const opened = position.openedAt === undefined ? "" : ` · ouverte le ${dateFr(parisDay(position.openedAt))}`;
    const source = { source: "IG", symbol: position.epic };
    return {
      // What the drawings of the chart are kept under: the market, not the position.
      isin: `IG:${position.epic}`,
      name: position.name,
      kind: "OTHER",
      watched: false,
      price: position.price,
      dayChangePct: position.dayChange,
      session: position.closed ? "fermé" : undefined,
      sources: [{ ...source, label: "IG", rank: 0 }],
      chosen: source,
      sheetRead: true,
      market: {
        detail: `${KIND[account.kind] ?? account.kind} · ${sized(position)}${opened}`,
        gain: gain === undefined ? undefined : money(gain, position.currency, true),
        tone: gain === undefined ? "" : sensPerso(gain),
      },
    };
  }

  const feed: ChartFeed = {
    async instrument(key) {
      const found = heldOf(key);
      if (!found) throw new Error(`Position fermée : ${key}`);
      return instrumentOf(found);
    },
    async data(key, unit, indicators) {
      const found = heldOf(key);
      if (!found) throw new Error(`Position fermée : ${key}`);
      const { position } = found;
      const data = await leverageChartData(connection, position.epic, unit, indicators);
      const levels = [{ price: position.openLevel, title: "Ouverture", colour: "--laiton" }];
      if (position.stopLevel !== undefined) levels.push({ price: position.stopLevel, title: "Stop", colour: "--baisse" });
      if (position.limitLevel !== undefined) {
        levels.push({ price: position.limitLevel, title: "Limite", colour: "--hausse" });
      }
      const trades =
        position.openedAt === undefined
          ? []
          : [{ t: position.openedAt, side: position.side, qty: position.size, amount: position.openLevel * position.size }];
      return { ...data, levels, trades };
    },
  };

  return {
    feed,
    /** Another broker opens: nothing of the last one, and the position it was left on. */
    reset(key?: string): void {
      connection = "";
      accounts = [];
      periods = [];
      kind = "ALL";
      selected = key ?? null;
      asked = null;
      list.replaceChildren();
      panel.replaceChildren();
    },
    /** The figures just read; returns the position to chart, `null` when none is open. */
    show(from: string, view: LeverageView, gains: LeveragePeriods[]): string | null {
      connection = from;
      accounts = view.accounts;
      periods = gains;
      if (kind !== "ALL" && !accounts.some((account) => account.kind === kind)) kind = "ALL";
      // A position that was closed leaves its place to the first one.
      const rows = held();
      if (!rows.some(({ account, position }) => keyOf(account, position) === selected)) {
        selected = rows.length ? keyOf(rows[0].account, rows[0].position) : null;
      }
      if (selected === null) asked = null;
      render();
      return selected;
    },
    select(key: string): void {
      selected = key;
      asked = key;
      renderList();
    },
    selected: () => selected,
    /** Whether the chart of the chosen position was asked. */
    opened: () => asked !== null && asked === selected,
  };
}
