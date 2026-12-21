// Updates of Vigie (§ 5.3 of PLAN-3): a quiet check, a green icon next to the name when one is found,
// and the dialog of « Vigie x.y.z » (to look for one, read the news and install on a click).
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
  const name = document.querySelector<HTMLButtonElement>(".nom-app")!;
  const icon = document.querySelector<SVGElement>("#majIcone")!;
  const fond = node("div", "dialogue-fond");
  fond.id = "majFenetre";
  fond.dataset.ouvert = "false";
  document.body.appendChild(fond);

  let current = "";
  let found: UpdateInfo | null = null;
  let installing = false;
  let auto = true;
  /** What the last look for an update said, shown in the dialog. */
  let note: { text: string; error: boolean } = { text: "Aucune nouvelle version connue.", error: false };

  function showIcon(): void {
    // An SVG has no `hidden` property: the attribute is set by hand.
    icon.toggleAttribute("hidden", found === null);
    const title = found ? `Vigie ${current} · la version ${found.version} est disponible` : `Vigie ${current}`;
    name.title = title;
    name.setAttribute("aria-label", found ? title : `Vigie ${current} : version et mises à jour`);
  }

  async function check(): Promise<UpdateInfo | null> {
    const info = await updateCheck();
    found = info;
    showIcon();
    return info;
  }

  // ---- Dialog ----
  function close(): void {
    if (installing) return;
    fond.dataset.ouvert = "false";
    fond.replaceChildren();
  }

  /** Draws the dialog again: the update found, or the version alone. */
  function render(): void {
    const update = found;
    const dialog = node("div", "dialogue maj-dialogue");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-label", "Version de Vigie");
    const head = node("header");
    head.append(node("h2", "", `Vigie ${current}`));

    const body = node("div", "corps");
    const bar = node("progress");
    bar.max = 100;
    bar.hidden = true;
    const state = node("p", "etat-maj");
    if (update) {
      const published = update.date ? ` du ${dateFr(update.date)}` : "";
      body.append(node("p", "", `Version installée : ${current} · Nouvelle version : ${update.version}${published}`));
      body.append(node("h3", "", "Nouveautés"));
      body.append(node("div", "notes-version", update.notes.trim() || "Pas de notes pour cette version."));
      body.append(node("p", "", "Tes données (base, réglages, codes) sont conservées. Vigie va se fermer puis redémarrer."));
      body.append(bar, state);
    }

    const autoLabel = node("label");
    const autoBox = node("input");
    autoBox.type = "checkbox";
    autoBox.checked = auto;
    autoLabel.append(autoBox, " Rechercher les mises à jour automatiquement");
    const row = node("div", "ligne");
    const checkButton = button("Rechercher maintenant", "bascule");
    const result = node("span", note.error ? "baisse" : "tres-discret", note.text);
    row.append(checkButton, result);
    body.append(autoLabel, row);

    const foot = node("footer");
    const later = button(update ? "Plus tard" : "Fermer");
    foot.append(later);
    let install: HTMLButtonElement | null = null;
    if (update) {
      install = button("Installer et redémarrer", "bouton principal");
      foot.append(install);
    }

    later.addEventListener("click", close);
    autoBox.addEventListener("change", () => {
      auto = autoBox.checked;
      settingsSet(AUTO_KEY, auto ? "1" : "0").catch((error: unknown) => console.error(error));
    });
    checkButton.addEventListener("click", async () => {
      checkButton.disabled = true;
      result.className = "tres-discret";
      result.textContent = "Recherche…";
      try {
        const info = await check();
        note = { text: info ? `La version ${info.version} est disponible.` : "Vigie est à jour.", error: false };
      } catch (error) {
        note = { text: errorText(error), error: true };
      }
      if (!installing) render();
    });
    install?.addEventListener("click", async () => {
      installing = true;
      later.disabled = true;
      install.disabled = true;
      checkButton.disabled = true;
      autoBox.disabled = true;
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
        note = { text: "Aucune nouvelle version connue.", error: false };
        showIcon();
        autoBox.disabled = false;
        checkButton.disabled = false;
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
    checkButton.focus();
  }

  fond.addEventListener("click", (event) => {
    if (event.target === fond) close();
  });
  name.addEventListener("click", render);

  /** A check nobody asked for: its failures only go to the log of the core. */
  async function quietCheck(): Promise<void> {
    if (!auto) return;
    try {
      await check();
    } catch (error) {
      console.warn(error);
    }
  }

  return {
    /** Reads the version and the setting, then plans the checks. */
    async start(): Promise<void> {
      current = await appVersion();
      document.querySelector("#versionApp")!.textContent = current;
      showIcon();
      auto = (await settingsGet(AUTO_KEY)) !== "0";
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
