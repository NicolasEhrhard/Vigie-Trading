// What a broker of leveraged accounts closed: the result, month by month and market by market,
// then each position. One account at a time: two currencies are never added.
import { leverageHistory, type ConnectionCard, type LeverageHistoryAccount } from "../api";
import { dateFr, estDiscret, nombre, onDiscret, parisDay, qte, sensPerso } from "../format";
import { isCash } from "./courtiers/choix";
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

/** The result of the closed positions added one after the other, from zero. */
function curve(account: LeverageHistoryAccount): SVGElement {
  const NS = "http://www.w3.org/2000/svg";
  const sums = [0];
  for (let i = account.closed.length - 1; i >= 0; i--) sums.push(sums[sums.length - 1] + account.closed[i].gain);
  const top = Math.max(...sums);
  const bottom = Math.min(...sums);
  const span = top - bottom || 1;
  const y = (value: number) => 4 + ((top - value) / span) * 112;
  const x = (rank: number) => (rank / Math.max(1, sums.length - 1)) * 600;
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 600 120");
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("class", "courbe-cumul");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", "Résultat cumulé des positions fermées");
  const zero = document.createElementNS(NS, "line");
  for (const [name, value] of [["x1", 0], ["x2", 600], ["y1", y(0)], ["y2", y(0)]] as const) {
    zero.setAttribute(name, String(value));
  }
  const path = document.createElementNS(NS, "polyline");
  path.setAttribute("points", sums.map((value, i) => `${x(i)},${y(value)}`).join(" "));
  svg.append(zero, path);
  return svg;
}

function accountNodes(account: LeverageHistoryAccount): HTMLElement[] {
  const { totals, currency } = account;
  const amount = (value: number) => money(value, currency, true);
  const signed = (value: number): Cell => [amount(value), `num ${value === 0 ? "" : sensPerso(value)}`];
  const optional = (value: number | undefined) => (value === undefined ? "—" : amount(value));

  if (account.since === undefined) {
    return [node("p", "discret", "Aucune opération n'a encore été lue pour ce compte.")];
  }

  const tiles = node("div", "chiffres-levier");
  tiles.append(
    figure("Résultat des positions fermées", amount(totals.gain), "", sensPerso(totals.gain)),
    figure("Positions fermées", String(totals.trades), `${count(totals.wins, "gagnante")} · ${count(totals.losses, "perdante")}`),
    figure(
      "Réussite",
      totals.trades === 0 || estDiscret() ? "—" : `${Math.round((totals.wins / totals.trades) * 100)} %`,
      "gagnantes sur fermées",
    ),
    figure("Gain moyen", optional(account.averageWin), "par position gagnante"),
    figure("Perte moyenne", optional(account.averageLoss), "par position perdante"),
    figure("Frais et ajustements", amount(totals.other), "hors résultat ci-dessus", sensPerso(totals.other)),
    figure("Dépôts", money(totals.deposits, currency)),
    figure("Retraits", money(-totals.withdrawals, currency)),
  );
  const period = `Depuis le ${dateFr(parisDay(account.since))}${account.asOf === undefined ? "" : ` · lu le ${moment(account.asOf)}`}`;
  const parts = [section("Vue d’ensemble", period, tiles)];

  if (account.closed.length > 1 && !estDiscret()) {
    parts.push(section("Résultat cumulé", "Une marche par position fermée, sans les frais.", curve(account)));
  }

  parts.push(
    section(
      "Mois par mois",
      "",
      table(
        [["Mois"], ["Fermées", "num"], ["Résultat", "num"], ["Frais et ajustements", "num"], ["Dépôts", "num"], ["Retraits", "num"]],
        account.months.map((month) => [
          [monthName(month.month)],
          [String(month.trades), "num"],
          signed(month.gain),
          signed(month.other),
          [money(month.deposits, currency), "num"],
          [money(-month.withdrawals, currency), "num"],
        ]),
      ),
    ),
  );

  if (account.closed.length === 0) {
    parts.push(section("Positions fermées", "", node("p", "discret", "Aucune position fermée sur la période.")));
    return parts;
  }

  parts.push(
    section(
      "Par marché",
      "",
      table(
        [["Marché"], ["Fermées", "num"], ["Résultat", "num"]],
        account.markets.map((market) => [[market.name], [String(market.trades), "num"], signed(market.gain)]),
      ),
    ),
    section(
      "Positions fermées",
      "",
      table(
        [["Fermée le"], ["Marché", "texte"], ["Sens", "texte"], ["Taille", "num"], ["Ouverture", "num"], ["Clôture", "num"], ["Durée", "num"], ["Résultat", "num"]],
        account.closed.map((position) => [
          [dateFr(parisDay(position.closedAt))],
          [position.name, "texte"],
          [position.side === undefined ? "—" : position.side === "BUY" ? "Achat" : "Vente", "texte"],
          [position.size === undefined ? "—" : qte(position.size), "num"],
          [position.openLevel === undefined ? "—" : nombre(position.openLevel), "num"],
          [position.closeLevel === undefined ? "—" : nombre(position.closeLevel), "num"],
          [lasted(position.openedAt, position.closedAt), "num"],
          signed(position.gain),
        ]),
      ),
    ),
  );
  return parts;
}

export function createHistorique(current: () => ConnectionCard | null) {
  const root = document.querySelector<HTMLElement>("#historiqueLevier")!;
  /** The account chosen, and the broker last asked for, so that a late answer is dropped. */
  let chosen = "";
  let asked = "";
  let accounts: LeverageHistoryAccount[] = [];
  let drawn = "";

  function render(): void {
    const account = accounts.find((one) => one.id === chosen) ?? accounts[0];
    // Read again once a minute: the page is redrawn only when something changed.
    const key = JSON.stringify([account, accounts.length, estDiscret()]);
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
    parts.push(...accountNodes(account));
    parts.push(node("p", "discret", "Les comptes à levier ne sont pas encore calculés dans la fiscalité."));
    root.replaceChildren(...parts);
  }

  async function refresh(): Promise<void> {
    const card = current();
    if (!card || isCash(card)) return;
    if (asked !== card.id) {
      asked = card.id;
      accounts = [];
      drawn = "";
      root.replaceChildren(node("p", "discret", "Lecture de l'historique…"));
    }
    try {
      const read = await leverageHistory(card.id);
      if (asked !== card.id) return;
      accounts = read.accounts;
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
