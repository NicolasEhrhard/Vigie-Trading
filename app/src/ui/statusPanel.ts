import {
  authLogout,
  errorsRecent,
  settingsGet,
  settingsSet,
  type AuthStatus,
  type ErrorRow,
} from "../api";
import { dateFr, parisDay, parisParts } from "../format";

/** An error this recent turns the indicator red. */
const RECENT_SECS = 10 * 60;
const CHECK_EVERY_MS = 15_000;

/** A quantity gap is listed but says nothing of a service that stopped answering. */
function serviceFailed(row: ErrorRow): boolean {
  return !(row.source === "APP" && row.topic === "positions");
}

const SERVICES: Record<string, string> = {
  TRADE_REPUBLIC: "Trade Republic",
  YAHOO: "Yahoo",
  BINANCE: "Binance",
  OPENFIGI: "OpenFIGI",
  APP: "Application",
  ANTHROPIC: "Claude",
  GOOGLE_NEWS: "Google Actualités",
};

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

function time(ts: number): string {
  const { hour, minute, second } = parisParts(ts);
  const clock = [hour, minute, second].map((part) => String(part).padStart(2, "0")).join(":");
  const day = parisDay(ts);
  return day === parisDay(Date.now() / 1000) ? clock : `${dateFr(day)} ${clock}`;
}

/** Section « Fenêtre »: whether closing the window leaves Vigie in the notification area. */
function windowSection(): HTMLElement {
  const key = "tray.keep";
  // The same look as the section « Version » above it.
  const section = node("div", "version-app");
  const label = node("label");
  const box = node("input");
  box.type = "checkbox";
  label.append(box, " Garder Vigie dans la zone de notification quand je ferme la fenêtre");
  section.append(node("h3", "", "Fenêtre"), label);
  const report = (error: unknown) => console.error(error);
  settingsGet(key)
    .then((value) => {
      box.checked = value === "1";
    })
    .catch(report);
  box.addEventListener("change", () => {
    settingsSet(key, box.checked ? "1" : "0").catch(report);
  });
  return section;
}

/** State of the connections, shown in the top bar and in the full screen ribbon. */
export function createStatusPanel(extra?: HTMLElement) {
  const indicators = [...document.querySelectorAll<HTMLButtonElement>(".connexion")];

  const panel = node("div", "panneau-etat");
  panel.hidden = true;
  const list = node("ul");
  const logout = node("button", "", "Se déconnecter et oublier mes identifiants");
  const close = node("button", "bascule", "Fermer");
  logout.type = "button";
  close.type = "button";
  const foot = node("div", "pied");
  foot.append(logout, close);
  panel.append(list);
  if (extra) panel.append(extra);
  panel.append(windowSection(), foot);
  document.body.appendChild(panel);

  let status: AuthStatus = { state: "reconnecting" };
  let errors: ErrorRow[] = [];

  function render(): void {
    const failing = errors.some(
      (row) => serviceFailed(row) && row.ts > Date.now() / 1000 - RECENT_SECS,
    );
    // A lost or pending connection is said first: it explains the errors.
    const shown: [string, string] | null =
      status.state === "waitingConfirmation"
        ? ["attente", "Confirme la connexion sur ton téléphone"]
        : status.state === "reconnecting"
          ? ["attente", "Reconnexion…"]
          : status.state !== "connected"
            ? null
            : failing
              ? ["erreur", "Un service ne répond plus"]
              : ["ok", "Trade Republic connecté"];
    for (const indicator of indicators) {
      indicator.hidden = shown === null;
      indicator.dataset.etat = shown?.[0] ?? "";
      indicator.textContent = shown?.[1] ?? "";
      // In a narrow window only the dot stays; the title says what it means.
      indicator.title = shown?.[1] ?? "";
    }
    if (shown === null) panel.hidden = true;
  }

  function renderList(): void {
    list.replaceChildren(
      ...errors.map((row) => {
        const line = node("li");
        line.append(
          node("span", "num", time(row.ts)),
          node("span", "", SERVICES[row.source] ?? row.source),
          node("span", "discret", row.topic),
          node("div", "message tres-discret", row.message),
        );
        return line;
      }),
    );
  }

  async function readErrors(): Promise<void> {
    errors = await errorsRecent();
    render();
    if (!panel.hidden) renderList();
  }

  // Many failures can come together: one read for all of them.
  let planned = false;
  function errorsChanged(): void {
    if (planned) return;
    planned = true;
    setTimeout(() => {
      planned = false;
      readErrors().catch((error) => console.error(error));
    }, 300);
  }

  for (const indicator of indicators) {
    indicator.addEventListener("click", (event) => {
      event.stopPropagation();
      panel.hidden = !panel.hidden;
      if (panel.hidden) return;
      const box = indicator.getBoundingClientRect();
      const left = Math.max(8, Math.min(box.left, innerWidth - panel.offsetWidth - 8));
      panel.style.left = `${left}px`;
      panel.style.top = `${box.bottom + 4}px`;
      renderList();
      errorsChanged();
    });
  }
  close.addEventListener("click", () => {
    panel.hidden = true;
  });
  logout.addEventListener("click", async () => {
    panel.hidden = true;
    await authLogout();
  });
  document.addEventListener("click", (event) => {
    if (!panel.contains(event.target as Node)) panel.hidden = true;
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") panel.hidden = true;
  });
  // The red state ends by itself ten minutes after the last error.
  setInterval(render, CHECK_EVERY_MS);

  return {
    errorsChanged,
    update(next: AuthStatus): void {
      status = next;
      render();
    },
  };
}
