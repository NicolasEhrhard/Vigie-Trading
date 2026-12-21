// The settings: the panel of the cog of the top bar. The theme, the discreet mode and the state of
// the brokers are here; the alerts keep their own panel, the bell next to it.
import { estDiscret, onDiscret } from "../format";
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

/** « Mode discret » : a box that hides the amounts, as the D key does. */
function discretSection(toggle: () => void): HTMLElement {
  const section = node("section", "reglage-discret");
  const label = node("label");
  const box = node("input");
  box.type = "checkbox";
  label.append(box, " Masquer les montants (D)");
  const show = () => {
    box.checked = estDiscret();
  };
  box.addEventListener("change", () => {
    toggle();
    // The D key must work again right after the click.
    box.blur();
  });
  // The key D and the menu of the tray change it too.
  onDiscret(show);
  show();
  section.append(node("h2", "", "Mode discret"), label);
  return section;
}

/**
 * The panel of the cog. `brokers` is the section of the state of the connections; `toggleDiscret`
 * turns the discreet mode on or off.
 */
export function createReglagesPanel(brokers: HTMLElement, toggleDiscret: () => void) {
  const cog = document.querySelector<HTMLButtonElement>("#reglagesApp")!;
  const panel = node("div", "panneau-alertes panneau-reglages");
  panel.id = "panneauReglages";
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Réglages");
  panel.append(themeSection(), discretSection(toggleDiscret), brokers);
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
