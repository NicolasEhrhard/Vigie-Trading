import type { LeverageAccount, LeverageView } from "../../api";
import { MASQUE, dateFr, estDiscret, nombre, parisDay, parisParts, qte, sensPerso, signe } from "../../format";

export const KIND: Record<string, string> = { CFD: "CFD", SPREADBET: "Spread betting" };

export function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

/** « 1 250,50 € » or « 1 250,50 USD »: an amount in the currency it is written in. Hidden when discreet. */
export function money(value: number, currency: string, withSign = false): string {
  if (estDiscret()) return `${MASQUE} ${currency === "EUR" ? "€" : currency}`;
  const unit = currency === "EUR" ? "€" : currency;
  return `${withSign ? signe(value) : value < 0 ? "−" : ""}${nombre(Math.abs(value))} ${unit}`;
}

/** « 15 déc. 2026 à 18:02 ». */
export function moment(ts: number): string {
  const { hour, minute } = parisParts(ts);
  const clock = [hour, minute].map((part) => String(part).padStart(2, "0")).join(":");
  return `${dateFr(parisDay(ts))} à ${clock}`;
}

export function figure(label: string, value: string, hint = "", tone = ""): HTMLElement {
  const tile = node("div", "chiffre-levier");
  tile.append(node("span", "discret", label), node("strong", `num ${tone}`, value));
  if (hint) tile.append(node("span", "discret", hint));
  return tile;
}

function accountNode(account: LeverageAccount): HTMLElement {
  const block = node("section", "compte-levier");
  const head = node("div", "entete-compte");
  head.append(
    node("strong", "", account.label),
    node("span", "discret", `${KIND[account.kind] ?? account.kind} · ${account.currency}`),
  );
  block.append(head);

  if (account.capital === undefined) {
    block.append(node("p", "discret", "Ce compte n'a pas encore été lu."));
    return block;
  }
  const currency = account.currency;
  const tiles = node("div", "chiffres-levier");
  tiles.append(
    figure("Capital", money(account.capital, currency), "fonds + gains en cours"),
    figure(
      "Gains en cours",
      money(account.runningGain ?? 0, currency, true),
      "",
      sensPerso(account.runningGain ?? 0),
    ),
    figure("Marge utilisée", money(account.margin ?? 0, currency)),
    figure("Disponible", money(account.available ?? 0, currency)),
    figure(
      "Exposition",
      account.exposure === undefined ? "—" : money(account.exposure, currency),
      "valeur des positions : ce n'est pas ton argent",
    ),
    figure(
      "Levier",
      account.leverage === undefined ? "—" : `× ${nombre(account.leverage)}`,
      "exposition ÷ capital",
    ),
  );
  block.append(tiles);
  if (account.exposure === undefined && account.positions.length > 0) {
    block.append(
      node(
        "p",
        "discret",
        "L'exposition et le levier attendent un cours pour chaque position, toutes dans la devise du compte : Vigie ne convertit pas de devise ici.",
      ),
    );
  }
  if (account.gainsAgree === false) {
    block.append(
      node(
        "p",
        "alerte-levier",
        "Le gain que Vigie calcule pour les positions ne retombe pas sur celui d'IG. Les chiffres du compte sont ceux d'IG ; l'écart est écrit dans le journal.",
      ),
    );
  }

  if (account.positions.length === 0) {
    block.append(node("p", "discret", "Aucune position ouverte."));
  } else {
    const table = node("table", "capacites-table positions-levier");
    const header = node("tr");
    for (const [title, numeric] of [
      ["Marché", false],
      ["Sens", false],
      ["Taille", true],
      ["Ouverture", true],
      ["Cours", true],
      ["Gain en cours", true],
    ] as const) {
      header.append(node("th", numeric ? "num" : "", title));
    }
    table.append(header);
    for (const position of account.positions) {
      const line = node("tr");
      const gain = node(
        "td",
        `num ${position.gain === undefined ? "" : sensPerso(position.gain)}`,
        position.gain === undefined ? "—" : money(position.gain, position.currency, true),
      );
      line.append(
        node("th", "", position.name),
        node("td", "", position.side === "BUY" ? "Achat" : "Vente"),
        node("td", "num", qte(position.size)),
        node("td", "num", nombre(position.openLevel)),
        node("td", "num", position.price === undefined ? "—" : nombre(position.price)),
        gain,
      );
      table.append(line);
    }
    block.append(table);
  }
  if (account.asOf !== undefined) block.append(node("p", "discret", `Lu le ${moment(account.asOf)}`));
  return block;
}

/**
 * What a leveraged connection holds: per account, its capital, its gains in progress, its margin,
 * its exposure and its leverage, then its positions. The exposure and the leverage are told apart
 * from the capital and never added to it.
 */
export function renderLeverage(view: LeverageView): HTMLElement {
  const root = node("div", "detail-levier");
  if (view.accounts.length === 0) {
    root.append(node("p", "discret", "Aucun compte n'a encore été lu."));
    return root;
  }
  root.append(...view.accounts.map(accountNode));
  return root;
}
