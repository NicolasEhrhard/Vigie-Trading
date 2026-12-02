// Updates of Vigie (§ 5.3 of PLAN-3): a quiet check, a banner, and a dialog that installs on a click.
// The release notes come from the Internet: they are shown with `textContent` only.
import {
  appVersion,
  onUpdateProgress,
  settingsGet,
  settingsSet,
  updateCheck,
  updateInstall,
  type UpdateInfo,
} from "../api";
import { dateFr } from "../format";

const AUTO_KEY = "update.auto";
const FIRST_CHECK_MS = 15_000;
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  if (className) created.className = className;
  if (text !== undefined) created.textContent = text;
  return created;
}

function button(label: string, className = "bouton"): HTMLButtonElement {
  const created = node("button", className, label);
  created.type = "button";
  return created;
}

const errorText = (error: unknown) => (typeof error === "string" ? error : "La mise à jour a échoué.");

export function createMiseAJour() {
  const banner = document.querySelector<HTMLButtonElement>("#maj")!;
  const fond = node("div", "dialogue-fond");
  fond.id = "majFenetre";
  fond.dataset.ouvert = "false";
  document.body.appendChild(fond);

  let current = "";
  let found: UpdateInfo | null = null;
  let installing = false;

  // ---- Section « Version » of the status panel ----
  const section = node("div", "version-app");
  const versionLine = node("div", "", "Vigie");
  const autoLabel = node("label");
  const autoBox = node("input");
  autoBox.type = "checkbox";
  autoBox.checked = true;
  autoLabel.append(autoBox, " Rechercher les mises à jour automatiquement");
  const row = node("div", "ligne");
  const checkButton = button("Rechercher maintenant", "bascule");
  const result = node("span", "tres-discret");
  row.append(checkButton, result);
  section.append(node("h3", "", "Version"), versionLine, autoLabel, row);

  function showBanner(): void {
    banner.hidden = found === null;
    banner.textContent = found ? `Version ${found.version} disponible` : "";
    banner.title = found ? "Voir les nouveautés et installer" : "";
  }

  async function check(): Promise<UpdateInfo | null> {
    const info = await updateCheck();
    found = info;
    showBanner();
    return info;
  }

  // ---- Dialog ----
  function close(): void {
    if (installing) return;
    fond.dataset.ouvert = "false";
    fond.replaceChildren();
  }

  function open(): void {
    if (!found) return;
    const update = found;
    const dialog = node("div", "dialogue maj-dialogue");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-label", "Mise à jour de Vigie");
    const head = node("header");
    head.append(node("h2", "", "Mise à jour de Vigie"));

    const body = node("div", "corps");
    const published = update.date ? ` du ${dateFr(update.date)}` : "";
    body.append(node("p", "", `Version installée : ${current} · Nouvelle version : ${update.version}${published}`));
    body.append(node("h3", "", "Nouveautés"));
    body.append(node("div", "notes-version", update.notes.trim() || "Pas de notes pour cette version."));
    body.append(node("p", "", "Tes données (base, réglages, codes) sont conservées. Vigie va se fermer puis redémarrer."));
    const bar = node("progress");
    bar.max = 100;
    bar.hidden = true;
    const state = node("p", "etat-maj");
    body.append(bar, state);

    const foot = node("footer");
    const later = button("Plus tard");
    const install = button("Installer et redémarrer", "bouton principal");
    foot.append(later, install);

    later.addEventListener("click", close);
    install.addEventListener("click", async () => {
      installing = true;
      later.disabled = true;
      install.disabled = true;
      bar.hidden = false;
      bar.removeAttribute("value");
      state.className = "etat-maj";
      state.textContent = "Téléchargement…";
      const unlisten = await onUpdateProgress(({ received, total }) => {
        if (!total) return;
        const percent = Math.min(100, Math.floor((received / total) * 100));
        bar.value = percent;
        state.textContent = percent >= 100 ? "Installation… Vigie va redémarrer." : `Téléchargement… ${percent} %`;
      });
      try {
        await updateInstall();
        // Under Windows the installer closes Vigie before this line.
        state.textContent = "Installation… Vigie va redémarrer.";
      } catch (error) {
        installing = false;
        bar.hidden = true;
        state.className = "etat-maj baisse";
        state.textContent = `La mise à jour a échoué : ${errorText(error)}`;
        // The update must be checked again before another try.
        found = null;
        showBanner();
        const closeButton = button("Fermer");
        closeButton.addEventListener("click", close);
        foot.replaceChildren(closeButton);
      } finally {
        unlisten();
      }
    });

    dialog.append(head, body, foot);
    fond.replaceChildren(dialog);
    fond.dataset.ouvert = "true";
  }

  fond.addEventListener("click", (event) => {
    if (event.target === fond) close();
  });
  banner.addEventListener("click", open);

  checkButton.addEventListener("click", async (event) => {
    // The panel closes on clicks outside it; this one stays inside.
    event.stopPropagation();
    checkButton.disabled = true;
    result.className = "tres-discret";
    result.textContent = "Recherche…";
    try {
      const info = await check();
      result.textContent = info ? "" : "Vigie est à jour.";
      if (info) open();
    } catch (error) {
      result.className = "baisse";
      result.textContent = errorText(error);
    } finally {
      checkButton.disabled = false;
    }
  });

  autoBox.addEventListener("change", () => {
    settingsSet(AUTO_KEY, autoBox.checked ? "1" : "0").catch((error: unknown) => console.error(error));
  });

  /** A check nobody asked for: its failures only go to the log of the core. */
  async function quietCheck(): Promise<void> {
    if ((await settingsGet(AUTO_KEY)) === "0") return;
    try {
      await check();
    } catch (error) {
      console.warn(error);
    }
  }

  return {
    /** The section « Version », for the status panel. */
    section,
    /** Reads the version and the setting, then plans the checks. */
    async start(): Promise<void> {
      current = await appVersion();
      versionLine.textContent = `Vigie ${current}`;
      document.querySelector("#versionApp")!.textContent = current;
      // The version leaves the bar in a narrow window; the title keeps it.
      document.querySelector<HTMLElement>(".nom-app")!.title = `Vigie ${current}`;
      autoBox.checked = (await settingsGet(AUTO_KEY)) !== "0";
      setTimeout(() => void quietCheck(), FIRST_CHECK_MS);
      setInterval(() => void quietCheck(), CHECK_EVERY_MS);
    },
    /** Escape closes the dialog, except during the install; tells whether it was open. */
    closeTop(): boolean {
      if (fond.dataset.ouvert !== "true") return false;
      close();
      return true;
    },
  };
}
