// The margin of a broker of leveraged accounts: what is held of the capital, what a move against
// every market would cost, and where the exposure is. One account at a time: two currencies are
// never added.
import { leverageMargin, type ConnectionCard, type MarginAccount } from "../api";
import { estDiscret, nombre, onDiscret, sensPerso } from "../format";
import { figure, KIND, moment, money, node } from "./connexions/levier";

function section(title: string, ...content: Element[]): HTMLElement {
  const created = node("section");
  created.append(node("h2", "", title), ...content);
  return created;
}

function shockTable(account: MarginAccount): HTMLElement {
  const table = node("table", "donnees");
  const head = node("tr");
  head.append(node("th", "", "Mouvement"), node("th", "num", "Perte"), node("th", "num", "Capital restant"));
  table.append(head);
  for (const shock of account.shocks) {
    const line = node("tr");
    line.append(
      node("td", "", `${nombre(shock.percent, 0)} %`),
      node("td", `num ${sensPerso(-shock.loss)}`, money(-shock.loss, account.currency)),
      node("td", "num", shock.remaining === undefined ? "—" : money(shock.remaining, account.currency)),
    );
    table.append(line);
  }
  return table;
}

function exposureBars(account: MarginAccount): HTMLElement {
  const largest = Math.max(...account.markets.map((market) => market.exposure));
  const list = node("div", "expositions");
  for (const market of account.markets) {
    const track = node("span", "piste");
    const bar = node("i");
    // The length of a bar would tell the amounts apart in discreet mode.
    bar.style.width = estDiscret() || largest <= 0 ? "0" : `${(market.exposure / largest) * 100}%`;
    track.append(bar);
    list.append(node("span", "", market.name), track, node("span", "num", money(market.exposure, account.currency)));
  }
  return list;
}

function accountNodes(account: MarginAccount): HTMLElement[] {
  const amount = (value: number | undefined) => (value === undefined ? "—" : money(value, account.currency));
  if (account.asOf === undefined) {
    return [node("p", "discret", "Ce compte n'a pas encore été lu.")];
  }
  const tiles = node("div", "chiffres-levier");
  const share = account.marginShare === undefined || estDiscret() ? "" : `${nombre(account.marginShare, 0)} % du capital`;
  tiles.append(
    figure("Capital", amount(account.capital), "tes fonds et tes gains en cours"),
    figure("Marge utilisée", amount(account.margin), share),
    figure("Disponible", amount(account.available)),
    figure("Exposition", amount(account.exposure), "ce n'est pas ton argent"),
  );
  const parts = [section("Ta marge", node("p", "aide", `Lu le ${moment(account.asOf)}`), tiles)];

  if (account.shocks.length === 0) {
    const why =
      account.exposure === undefined
        ? "Vigie ne peut pas additionner tes positions : un marché sans cours, ou une autre devise que celle du compte."
        : "Aucune position ouverte sur ce compte.";
    parts.push(section("Si tous tes marchés vont contre toi", node("p", "discret", why)));
    return parts;
  }
  parts.push(
    section(
      "Si tous tes marchés vont contre toi",
      shockTable(account),
      node("p", "discret", "Calcul simple sur l'exposition, sans tenir compte des stops."),
    ),
    section("Exposition par marché", exposureBars(account)),
  );
  return parts;
}

export function createMarge(current: () => ConnectionCard | null) {
  const root = document.querySelector<HTMLElement>("#margeLevier")!;
  /** The account chosen, and the broker last asked for, so that a late answer is dropped. */
  let chosen = "";
  let asked = "";
  let accounts: MarginAccount[] = [];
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
    root.replaceChildren(...parts, ...accountNodes(account));
  }

  async function refresh(): Promise<void> {
    const card = current();
    if (!card?.capabilities.families.includes("LEVERAGED")) return;
    if (asked !== card.id) {
      asked = card.id;
      accounts = [];
      drawn = "";
      root.replaceChildren(node("p", "discret", "Lecture de la marge…"));
    }
    try {
      const read = await leverageMargin(card.id);
      if (asked !== card.id) return;
      accounts = read.accounts;
      render();
    } catch (error) {
      drawn = "";
      root.replaceChildren(node("p", "erreur", "Impossible de lire la marge de ce courtier."));
      throw error;
    }
  }

  onDiscret(() => {
    if (drawn) render();
  });

  return { refresh };
}
