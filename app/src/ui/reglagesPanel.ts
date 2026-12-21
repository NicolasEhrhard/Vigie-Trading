// The settings: the panel of the cog of the top bar. The theme, the state of the brokers (with
// the version and the window) are here; the alerts keep their own panel, the bell next to it.
import { onThemeChange, setTheme, themeChoice, THEME_LABELS, type ThemeChoice } from "../theme";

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

const CHOICES = Object.keys(THEME_LABELS) as ThemeChoice[];

/** « Thème » : one button per choice, the chosen one pressed. */
function themeSection(): HTMLElement {
  const section = node("section", "reglage-theme");
  const buttons = new Map<ThemeChoice, HTMLButtonElement>();
  const row = node("div", "choix-theme");
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", "Thème");
  for (const choice of CHOICES) {
    const button = node("button", "bascule", THEME_LABELS[choice]);
    button.type = "button";
    button.addEventListener("click", () => {
      setTheme(choice);
      show();
    });
    buttons.set(choice, button);
    row.append(button);
  }
  function show(): void {
    for (const [choice, button] of buttons) {
      button.setAttribute("aria-pressed", String(choice === themeChoice()));
    }
  }
  // A change of the system theme comes too, for the choice « Système ».
  onThemeChange(show);
  show();
  section.append(node("h2", "", "Thème"), row);
  return section;
}

/** The panel of the cog. `brokers` is the section of the state of the connections. */
export function createReglagesPanel(brokers: HTMLElement) {
  const cog = document.querySelector<HTMLButtonElement>("#reglagesApp")!;
  const panel = node("div", "panneau-alertes panneau-reglages");
  panel.id = "panneauReglages";
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Réglages");
  panel.append(themeSection(), brokers);
  document.body.appendChild(panel);

  function open(): void {
    panel.hidden = false;
    cog.setAttribute("aria-expanded", "true");
    panel.scrollTop = 0;
  }

  /** Tells whether it was open. */
  function close(): boolean {
    const wasOpen = !panel.hidden;
    panel.hidden = true;
    cog.setAttribute("aria-expanded", "false");
    return wasOpen;
  }

  cog.addEventListener("click", () => {
    if (!close()) open();
  });
  document.addEventListener("click", (event) => {
    const path = event.composedPath();
    if (!path.includes(panel) && !path.includes(cog)) close();
  });
  return { open, close };
}
