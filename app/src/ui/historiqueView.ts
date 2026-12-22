// What a broker of leveraged accounts closed: the result, month by month and market by market,
// then each position. One account at a time: two currencies are never added.
import {
  leverageHistory,
  leverageView,
  type ConnectionCard,
  type LeverageAccount,
  type LeverageHistoryAccount,
} from "../api";
import { dateFr, estDiscret, nombre, onDiscret, parisDay, qte, sensPerso } from "../format";
import { isCash } from "./courtiers/choix";
import { createCourbe } from "./courbeLevier";
import { grid } from "./grille";
import { figure, KIND, moment, money, node } from "./connexions/levier";

const MONTHS = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];

/** « décembre 2026 » from « 2026-12 ». */
function monthName(month: string): string {
  const [year, rank] = month.split("-");
  return `${MONTHS[Number(rank) - 1]} ${year}`;
}

/** « 3 j », « 5 h », « 12 min »: how long a position stayed open. */
function lasted(from: number | undefined, to: number): string {
  if (from === undefined || to < from) return "—";
  const minutes = Math.round((to - from) / 60);
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h`;
  return `${Math.round(minutes / 1440)} j`;
}

const count = (n: number, word: string) => `${n} ${word}${n > 1 ? "s" : ""}`;

type Cell = [string, string?];

function table(titles: Cell[], rows: Cell[][]): HTMLElement {
  const created = node("table", "donnees");
  const head = node("tr");
  for (const [title, style] of titles) head.append(node("th", style ?? "", title));
  created.append(head);
  for (const row of rows) {
    const line = node("tr");
    for (const [text, style] of row) line.append(node("td", style ?? "", text));
    created.append(line);
  }
  const box = node("div", "defile");
  box.append(created);
  return box;
}

function section(title: string, help: string, ...content: (Element | SVGElement)[]): HTMLElement {
  const created = node("section");
  created.append(node("h2", "", title));
  if (help) created.append(node("p", "aide", help));
  created.append(...content);
  return created;
}

const MOVEMENT = { FEE: "Frais", DIVIDEND: "Dividende", CASH: "Versement ou retrait", TRANSFER: "Virement entre comptes" };

/** The positions still open, as IG last gave them. */
function openSection(account: LeverageAccount | undefined): HTMLElement {
  const positions = account?.positions ?? [];
  const help = account?.asOf === undefined ? "" : `Lu le ${moment(account.asOf)}`;
  if (positions.length === 0) {
    return section("Positions ouvertes", help, node("p", "discret", "IG ne rend aucune position ouverte sur ce compte."));
  }
  return section(
    "Positions ouvertes",
    help,
    table(
      [["Ouverte le"], ["Marché", "texte"], ["Sens", "texte"], ["Taille", "num"], ["Ouverture", "num"], ["Cours", "num"], ["Gain en cours", "num"]],
      positions.map((position) => [
        [position.openedAt === undefined ? "—" : dateFr(parisDay(position.openedAt))],
        [position.name, "texte"],
        [position.side === "BUY" ? "Achat" : "Vente", "texte"],
        [qte(position.size), "num"],
        [nombre(position.openLevel), "num"],
        [position.price === undefined ? "—" : nombre(position.price), "num"],
        position.gain === undefined
          ? ["—", "num"]
          : [money(position.gain, position.currency, true), `num ${sensPerso(position.gain)}`],
      ]),
    ),
  );
}

function accountNodes(account: LeverageHistoryAccount, held: LeverageAccount | undefined, chart: HTMLElement): HTMLElement[] {
  const { totals, currency } = account;
  const amount = (value: number) => money(value, currency, true);
  const signed = (value: number): Cell => [amount(value), `num ${value === 0 ? "" : sensPerso(value)}`];
  const optional = (value: number | undefined) => (value === undefined ? "—" : amount(value));

  if (account.since === undefined) {
    return [openSection(held), node("p", "discret", "Aucune opération n'a encore été lue pour ce compte.")];
  }
  const net = totals.gain + totals.options + totals.fees + totals.dividends;

  const tiles = node("div", "chiffres-levier");
  tiles.append(
    figure("Résultat net", amount(net), "positions, options, frais et dividendes", sensPerso(net)),
    figure("Positions fermées", amount(totals.gain), `${totals.trades} · ${count(totals.wins, "gagnante")} · ${count(totals.losses, "perdante")}`, sensPerso(totals.gain)),
    figure(
      "Réussite",
      totals.trades === 0 || estDiscret() ? "—" : `${Math.round((totals.wins / totals.trades) * 100)} %`,
      "gagnantes sur fermées",
    ),
    figure("Gain moyen", optional(account.averageWin), "par position gagnante"),
    figure("Perte moyenne", optional(account.averageLoss), "par position perdante"),
    figure("Options à barrière", amount(totals.options), "primes reçues − payées", sensPerso(totals.options)),
    figure("Frais et intérêts", amount(totals.fees), "financement, commissions, taxes", sensPerso(totals.fees)),
    figure("Dividendes", amount(totals.dividends), "ajustements", sensPerso(totals.dividends)),
    figure("Versements", money(totals.deposits, currency)),
    figure("Retraits", money(-totals.withdrawals, currency)),
    figure("Virements entre comptes", amount(totals.transfers)),
  );
  const period = `Depuis le ${dateFr(parisDay(account.since))}${account.asOf === undefined ? "" : ` · lu le ${moment(account.asOf)}`}`;
  const parts = [section("Vue d’ensemble", period, tiles), openSection(held)];

  parts.push(
    section(
      "Ton compte face à l'indice",
      "La valeur de ce compte, avec ses options et ses frais, et ce que le même argent vaudrait sur l'indice, sans levier.",
      chart,
    ),
  );

  parts.push(
    section(
      "Mois par mois",
      "",
      table(
        [["Mois"], ["Fermées", "num"], ["Positions", "num"], ["Options", "num"], ["Frais", "num"], ["Dividendes", "num"], ["Versements", "num"], ["Retraits", "num"], ["Virements", "num"]],
        account.months.map((month) => [
          [monthName(month.month)],
          [String(month.trades), "num"],
          signed(month.gain),
          signed(month.options),
          signed(month.fees),
          signed(month.dividends),
          [money(month.deposits, currency), "num"],
          [money(-month.withdrawals, currency), "num"],
          signed(month.transfers),
        ]),
      ),
    ),
  );

  const key = (name: string) => `${account.id}:${name}`;
  const day = (ts: number): [string] => [dateFr(parisDay(ts))];
  const level = (value: number | undefined): [string] => [value === undefined ? "—" : nombre(value)];
  const sense = (side: string | undefined) => (side === undefined ? "—" : side === "BUY" ? "Achat" : "Vente");

  if (account.markets.length > 0) {
    parts.push(
      section(
        "Par marché",
        "",
        grid(key("markets"), {
          rows: account.markets.map((market, rank) => ({ ...market, rank: rank + 1 })),
          sort: { column: 0, desc: false },
          result: { of: (market) => market.gain, write: amount },
          columns: [
            { title: "Rang", num: true, value: (m) => m.rank, cell: (m) => [String(m.rank)] },
            { title: "Marché", value: (m) => m.name, cell: (m) => [m.name] },
            { title: "Fermées", num: true, value: (m) => m.trades, cell: (m) => [String(m.trades)] },
            { title: "Résultat", num: true, value: (m) => m.gain, cell: (m) => signed(m.gain) },
          ],
        }),
      ),
    );
  }

  if (account.closed.length > 0) {
    parts.push(
      section(
        "Positions fermées",
        "",
        grid(key("closed"), {
          rows: account.closed,
          sort: { column: 0, desc: true },
          result: { of: (position) => position.gain, write: amount },
          choice: { label: "Achat et vente", of: (position) => sense(position.side) },
          columns: [
            { title: "Fermée le", num: true, value: (p) => p.closedAt, cell: (p) => day(p.closedAt) },
            { title: "Marché", value: (p) => p.name, cell: (p) => [p.name] },
            { title: "Sens", value: (p) => sense(p.side), cell: (p) => [sense(p.side)] },
            { title: "Taille", num: true, value: (p) => p.size, cell: (p) => [p.size === undefined ? "—" : qte(p.size)] },
            { title: "Ouverture", num: true, value: (p) => p.openLevel, cell: (p) => level(p.openLevel) },
            { title: "Clôture", num: true, value: (p) => p.closeLevel, cell: (p) => level(p.closeLevel) },
            {
              title: "Durée",
              num: true,
              value: (p) => (p.openedAt === undefined ? undefined : p.closedAt - p.openedAt),
              cell: (p) => [lasted(p.openedAt, p.closedAt)],
            },
            { title: "Résultat", num: true, value: (p) => p.gain, cell: (p) => signed(p.gain) },
          ],
        }),
      ),
    );
  } else {
    parts.push(section("Positions fermées", "", node("p", "discret", "Aucune position fermée sur la période.")));
  }

  if (account.options.length > 0) {
    parts.push(
      section(
        "Options à barrière",
        "IG n'en donne que les primes. Sans prime reçue, l'option est perdue (barrière touchée) ou encore ouverte.",
        grid(key("options"), {
          rows: account.options,
          sort: { column: 0, desc: true },
          result: { of: (option) => option.received - option.paid, write: amount },
          columns: [
            { title: "Dernière prime", num: true, value: (o) => o.ts, cell: (o) => day(o.ts) },
            { title: "Option", value: (o) => o.name, cell: (o) => [o.name] },
            { title: "Payé", num: true, value: (o) => o.paid, cell: (o) => [money(o.paid, currency)] },
            { title: "Reçu", num: true, value: (o) => o.received, cell: (o) => [money(o.received, currency)] },
            { title: "Résultat", num: true, value: (o) => o.received - o.paid, cell: (o) => signed(o.received - o.paid) },
          ],
        }),
      ),
    );
  }

  if (account.movements.length > 0) {
    parts.push(
      section(
        "Frais, dividendes, versements et virements",
        "",
        grid(key("movements"), {
          rows: account.movements,
          sort: { column: 0, desc: true },
          result: { of: (line) => line.amount, write: amount },
          choice: { label: "Tous les types", of: (line) => MOVEMENT[line.kind] },
          columns: [
            { title: "Date", num: true, value: (l) => l.ts, cell: (l) => day(l.ts) },
            { title: "Type", value: (l) => MOVEMENT[l.kind], cell: (l) => [MOVEMENT[l.kind]] },
            { title: "Libellé", value: (l) => l.label, cell: (l) => [l.label] },
            { title: "Montant", num: true, value: (l) => l.amount, cell: (l) => signed(l.amount) },
          ],
        }),
      ),
    );
  }

  return parts;
}

export function createHistorique(current: () => ConnectionCard | null) {
  const root = document.querySelector<HTMLElement>("#historiqueLevier")!;
  /** The account chosen, and the broker last asked for, so that a late answer is dropped. */
  let chosen = "";
  let asked = "";
  let accounts: LeverageHistoryAccount[] = [];
  let held: LeverageAccount[] = [];
  let drawn = "";

  const curve = createCourbe();
  let connection = "";

  function render(): void {
    const account = accounts.find((one) => one.id === chosen) ?? accounts[0];
    // Read again once a minute: the page is redrawn only when something changed.
    const open = held.find((one) => one.id === account?.id);
    const key = JSON.stringify([account, open, accounts.length, estDiscret()]);
    if (key === drawn) return;
    drawn = key;
    if (!account) {
      root.replaceChildren(node("p", "discret", "Aucun compte n'a encore été lu."));
      return;
    }
    const parts: HTMLElement[] = [];
    if (accounts.length > 1) {
      const choice = node("div", "segments");
      for (const one of accounts) {
        const button = node("button", "", `${one.label} · ${KIND[one.kind] ?? one.kind}`);
        button.type = "button";
        button.setAttribute("aria-pressed", String(one.id === account.id));
        button.addEventListener("click", () => {
          chosen = one.id;
          render();
        });
        choice.append(button);
      }
      parts.push(choice);
    }
    curve.show(connection, account);
    parts.push(...accountNodes(account, open, curve.element));
    parts.push(node("p", "discret", "Les comptes à levier ne sont pas encore calculés dans la fiscalité."));
    root.replaceChildren(...parts);
  }

  async function refresh(): Promise<void> {
    const card = current();
    if (!card || isCash(card)) return;
    if (asked !== card.id) {
      asked = card.id;
      connection = card.id;
      accounts = [];
      held = [];
      drawn = "";
      root.replaceChildren(node("p", "discret", "Lecture de l'historique…"));
    }
    try {
      const [read, now] = await Promise.all([leverageHistory(card.id), leverageView(card.id)]);
      if (asked !== card.id) return;
      accounts = read.accounts;
      held = now.accounts;
      render();
    } catch (error) {
      drawn = "";
      root.replaceChildren(node("p", "erreur", "Impossible de lire l'historique de ce courtier."));
      throw error;
    }
  }

  onDiscret(() => {
    if (drawn) render();
  });

  return { refresh };
}
