// The alerts (§ 5.4 of PLAN-4): the sentence of each, and the panel of the bell of the top bar.
// The gains of the user, thresholds included, are hidden in discreet mode.
import {
  alertAdd,
  alertLog,
  alertRemove,
  alertsList,
  settingsGet,
  settingsSet,
  type Alert,
  type AlertLine,
} from "../api";
import { dateFr, estDiscret, eur, MASQUE, parisDay } from "../format";
import { marketLive, onMarketChange } from "../marche";
import { clock } from "./topbar";

const SEEN_KEY = "ui.alertes_vues";
const PORTFOLIO_KEY = "alerts.portfolio_day";
/** What the notification says too in discreet mode. */
const HIDDEN = "Une alerte de ton portefeuille s'est déclenchée.";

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

const FIGURE = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 2 });

/** « Le cours dépasse 64,00 € ». */
export function alertSentence(alert: Alert): string {
  const value = (name: string) => FIGURE.format(Math.abs(alert.params[name] ?? 0));
  const personal = (name: string) => (estDiscret() ? MASQUE : value(name));
  switch (alert.kind) {
    case "PRICE_ABOVE":
      return `Le cours dépasse ${eur(alert.params.price ?? 0)}`;
    case "PRICE_BELOW":
      return `Le cours passe sous ${eur(alert.params.price ?? 0)}`;
    case "DAY_MOVE":
      return `Le cours bouge de plus de ${value("pct")} % dans la journée`;
    case "VS_PRU":
      return `${(alert.params.pct ?? 0) > 0 ? "Mon gain" : "Ma perte"} dépasse ${personal("pct")} %`;
    case "DRAWDOWN":
      return `Le cours recule de ${value("pct")} % depuis son plus haut d'un an`;
    case "RSI":
      return `Le RSI passe sous ${value("below")} ou au-dessus de ${value("above")}`;
    case "MA_CROSS":
      return `La moyenne ${value("fast")} jours croise la ${value("slow")} jours`;
    case "HIGH_52W":
      return "Nouveau plus haut sur un an";
    case "LOW_52W":
      return "Nouveau plus bas sur un an";
    case "VOLUME":
      return `Le volume dépasse ${value("factor")} fois la moyenne`;
    case "EARNINGS_SOON":
      return `Des résultats approchent (${value("days")} jours avant)`;
    case "PORTFOLIO_DAY":
      return `Mon portefeuille bouge de plus de ${personal("pct")} % dans la journée`;
  }
}

/** One alert with its state and its cross. */
export function alertRow(alert: Alert, removed: () => unknown): HTMLElement {
  // One that does not come back stays, greyed.
  const row = node("div", `alerte${!alert.armed && !alert.rearm ? " eteinte" : ""}`);
  const text = node("span", "", alertSentence(alert));
  const state =
    !alert.armed && alert.lastTriggeredAt !== undefined
      ? `Déclenchée le ${dateFr(parisDay(alert.lastTriggeredAt))}`
      : "Active";
  text.appendChild(node("div", "etat tres-discret", state));
  const remove = node("button", "croix", "×");
  remove.type = "button";
  remove.setAttribute("aria-label", "Supprimer");
  remove.addEventListener("click", async () => {
    await alertRemove(alert.id);
    await removed();
  });
  row.append(text, remove);
  return row;
}

/** Whether a line of the journal tells something of the user's own gains. */
const isPersonal = (message: string) =>
  message.startsWith("Ton portefeuille") || message.includes("ton prix de revient");

/** The panel of the bell: « Mes alertes » and « Dernières alertes ». */
export function createAlertesPanel(
  onSelect: (isin: string) => void,
  brokers: HTMLElement,
  onOpened: () => void,
) {
  const bell = document.querySelector<HTMLButtonElement>("#cloche")!;
  const panel = node("div", "panneau-alertes");
  panel.id = "panneauAlertes";
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Alertes");

  // Built once, so that what is being typed survives a refresh.
  const form = node("form", "alerte-portefeuille");
  const input = node("input", "num");
  input.inputMode = "decimal";
  input.autocomplete = "off";
  input.setAttribute("aria-label", "Pourcentage de variation du portefeuille");
  const save = node("button", "bascule", "Enregistrer");
  save.type = "submit";
  form.append("Me prévenir quand mon portefeuille bouge de plus de ", input, " % dans la journée", save);
  const mine = node("div");
  const latest = node("ul", "dernieres");
  // The alerts on a price judge the prices that arrive: none arrive without the source.
  const waiting = node("p", "discret attente-cours", "Les alertes de cours attendent des cours en direct.");
  waiting.hidden = marketLive();
  onMarketChange((live) => {
    waiting.hidden = live;
  });
  panel.append(
    brokers,
    waiting,
    node("h2", "", "Mes alertes"),
    form,
    mine,
    node("h2", "", "Dernières alertes"),
    latest,
  );
  document.body.appendChild(panel);

  // Only the answer to the latest request is shown.
  let request = 0;

  function title(name: string, isin: string): HTMLElement {
    const button = node("button", "titre-alertes", name);
    button.type = "button";
    button.addEventListener("click", () => {
      close();
      onSelect(isin);
    });
    return button;
  }

  function showMine(alerts: Alert[]): void {
    const content: HTMLElement[] = [];
    const portfolio = alerts.filter((alert) => alert.isin === undefined);
    content.push(...portfolio.map((alert) => alertRow(alert, refresh)));
    const groups = new Map<string, Alert[]>();
    for (const alert of alerts) {
      if (alert.isin === undefined) continue;
      groups.set(alert.isin, [...(groups.get(alert.isin) ?? []), alert]);
    }
    const named = [...groups].sort(([, a], [, b]) => (a[0].name ?? "").localeCompare(b[0].name ?? "", "fr"));
    for (const [isin, list] of named) {
      content.push(title(list[0].name ?? isin, isin), ...list.map((alert) => alertRow(alert, refresh)));
    }
    if (!alerts.length) content.push(node("p", "discret aucune", "Aucune alerte."));
    mine.replaceChildren(...content);
  }

  function showLatest(lines: AlertLine[]): void {
    if (!lines.length) {
      latest.replaceChildren(node("li", "discret aucune", "Aucune alerte déclenchée."));
      return;
    }
    latest.replaceChildren(
      ...lines.map((line) => {
        const content = node(line.isin ? "button" : "div", "ligne");
        const message = estDiscret() && isPersonal(line.message) ? HIDDEN : line.message;
        content.append(
          node("span", "tres-discret quand", `${dateFr(parisDay(line.ts))} à ${clock(line.ts)}`),
          node("strong", "", line.name ?? "Portefeuille"),
          node("span", "", message),
        );
        const isin = line.isin;
        if (isin) {
          (content as HTMLButtonElement).type = "button";
          content.addEventListener("click", () => {
            close();
            onSelect(isin);
          });
        }
        const item = node("li");
        item.appendChild(content);
        return item;
      }),
    );
  }

  async function markSeen(): Promise<void> {
    bell.classList.remove("nouveau");
    await settingsSet(SEEN_KEY, String(Math.floor(Date.now() / 1000)));
  }

  /** The dot of the bell: something has triggered since the panel was last opened. */
  async function showDot(): Promise<void> {
    const [lines, seen] = await Promise.all([alertLog(), settingsGet(SEEN_KEY)]);
    bell.classList.toggle("nouveau", lines.length > 0 && lines[0].ts > Number(seen ?? 0));
  }

  async function refresh(): Promise<void> {
    if (panel.hidden) {
      await showDot();
      return;
    }
    const ticket = ++request;
    const [alerts, lines] = await Promise.all([alertsList(), alertLog()]);
    if (ticket !== request) return;
    // The percentage typed earlier is a threshold of the user's gains.
    if (estDiscret() && document.activeElement !== input) input.value = "";
    showMine(alerts);
    showLatest(lines);
    await markSeen();
  }

  async function open(): Promise<void> {
    panel.hidden = false;
    bell.setAttribute("aria-expanded", "true");
    onOpened();
    const typed = await settingsGet(PORTFOLIO_KEY);
    input.value = typed && !estDiscret() ? typed.replace(".", ",") : "";
    await refresh();
    panel.scrollTop = 0;
  }

  /** Tells whether it was open. */
  function close(): boolean {
    const wasOpen = !panel.hidden;
    panel.hidden = true;
    bell.setAttribute("aria-expanded", "false");
    return wasOpen;
  }

  const report = (error: unknown) => console.error(error);
  bell.addEventListener("click", () => {
    if (!close()) open().catch(report);
  });
  document.addEventListener("click", (event) => {
    // The path was taken at the click: a line removed since is still counted inside.
    const path = event.composedPath();
    if (!path.includes(panel) && !path.includes(bell)) close();
  });
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const pct = Number(input.value.replace(/\s/g, "").replace(",", "."));
    if (!(Number.isFinite(pct) && pct > 0)) {
      input.focus();
      return;
    }
    await alertAdd(null, "PORTFOLIO_DAY", { pct }, true);
    await settingsSet(PORTFOLIO_KEY, String(pct));
    await refresh();
  });

  return {
    refresh,
    close,
    open(): void {
      open().catch(report);
    },
  };
}
