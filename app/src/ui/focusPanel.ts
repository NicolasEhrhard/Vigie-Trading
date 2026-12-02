import {
  alertAdd,
  alertRemove,
  alertsList,
  positionDetail,
  type Alert,
  type Direction,
  type PositionDetail,
} from "../api";
import { dateFr, eur, montant, montantSigne, nomCompte, parisDay, pctPerso, qte, sensPerso } from "../format";

function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

const alertText = (alert: Alert) =>
  alert.direction === "ABOVE" ? "Si le cours dépasse" : "Si le cours passe sous";

/** « 64,5 » or « 1 250 » as typed by the user. */
function typedPrice(text: string): number | null {
  const value = Number(text.replace(/\s/g, "").replace(",", "."));
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** Right column of the full screen: position, operations and alerts of the instrument. */
export function createFocusPanel() {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const positionBlock = find("#position");
  const journal = find("#journal");
  const alertsBlock = find("#alertes");

  const list = node("div");
  const form = node("form", "saisie-alerte");
  const input = node("input", "num");
  input.inputMode = "decimal";
  input.autocomplete = "off";
  input.setAttribute("aria-label", "Prix de l'alerte");
  const choices = node("div", "segments");
  for (const [direction, label] of [
    ["ABOVE", "Dépasse"],
    ["BELOW", "Passe sous"],
  ] as const) {
    const button = node("button", "", label);
    button.type = "submit";
    button.value = direction;
    choices.appendChild(button);
  }
  form.append(input, choices);
  alertsBlock.replaceChildren(list, form);

  let isin: string | null = null;
  // Only the answer to the latest request is shown.
  let request = 0;

  function showPosition(detail: PositionDetail | null): void {
    if (!detail?.account) {
      positionBlock.replaceChildren(
        node("h2", "", "Ma position"),
        node("p", "contenu discret", "Tu ne détiens pas ce titre."),
      );
    } else {
      const content = node("div", "contenu");
      const gain = node(
        "div",
        `num depuis-achat ${sensPerso(detail.gain)}`,
        `${montantSigne(detail.gain)} (${pctPerso(detail.gainPct)}) depuis l'achat`,
      );
      const figures = node("div", "chiffres num");
      const figure = (label: string, value: string, tone = "") => {
        figures.append(node("span", "discret", label), node("span", tone, value));
      };
      figure("Quantité", qte(detail.qty));
      figure("Prix de revient", eur(detail.pru));
      figure("Gain aujourd'hui", montantSigne(detail.gainToday), sensPerso(detail.gainToday));
      figure("Dividendes reçus", montant(detail.dividends));
      content.append(node("div", "gros num", montant(detail.value)), gain, figures);
      positionBlock.replaceChildren(
        node("h2", "", `Ma position dans mon ${nomCompte(detail.account)}`),
        content,
      );
    }

    const trades = detail?.trades ?? [];
    if (!trades.length) {
      journal.replaceChildren(node("li", "discret aucune", "Aucune opération."));
      return;
    }
    journal.replaceChildren(
      ...trades.map((trade) => {
        const bought = trade.side === "BUY";
        const text = node("span", "", `${bought ? "Achat" : "Vente"} de ${qte(trade.qty)}`);
        text.appendChild(node("div", "tres-discret date", dateFr(parisDay(trade.ts))));
        const line = node("li");
        line.append(
          node("i", `tri ${bought ? "achat" : "vente"}`),
          text,
          node("span", "num", montant(trade.amount)),
        );
        return line;
      }),
    );
  }

  function showAlerts(alerts: Alert[]): void {
    list.replaceChildren(
      ...alerts.map((alert) => {
        const row = node("div", "alerte");
        const price = node("span", "num", eur(alert.price));
        const remove = node("button", "croix", "×");
        remove.type = "button";
        remove.setAttribute("aria-label", "Supprimer");
        remove.addEventListener("click", async () => {
          await alertRemove(alert.id);
          await refresh();
        });
        price.appendChild(remove);
        row.append(node("span", "", alertText(alert)), price);
        return row;
      }),
    );
  }

  async function refresh(): Promise<void> {
    const current = isin;
    if (!current) return;
    const ticket = ++request;
    const [detail, alerts] = await Promise.all([positionDetail(current), alertsList(current)]);
    if (ticket !== request) return;
    showPosition(detail);
    showAlerts(alerts);
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const direction = (event.submitter as HTMLButtonElement | null)?.value as Direction | undefined;
    const price = typedPrice(input.value);
    if (!isin || !direction || price === null) {
      input.focus();
      return;
    }
    input.value = "";
    await alertAdd(isin, direction, price);
    await refresh();
  });

  return {
    refresh,
    async open(next: string): Promise<void> {
      if (next !== isin) input.value = "";
      isin = next;
      await refresh();
    },
  };
}
