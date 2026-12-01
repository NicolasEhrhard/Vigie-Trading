import { getCurrentWindow } from "@tauri-apps/api/window";
import { ColorType, LineStyle, type ChartOptions, type DeepPartial } from "lightweight-charts";
import { settingsGet, settingsSet } from "./api";
import { css } from "./format";

export type ThemeChoice = "system" | "light" | "dark";
type Theme = "light" | "dark";

export const THEME_LABELS: Record<ThemeChoice, string> = {
  system: "Système",
  light: "Clair",
  dark: "Sombre",
};
const CHOICES = Object.keys(THEME_LABELS) as ThemeChoice[];
const KEY = "ui.theme";
const light = matchMedia("(prefers-color-scheme: light)");
const listeners = new Set<() => void>();

const isChoice = (text: string | null): text is ThemeChoice =>
  CHOICES.includes(text as ThemeChoice);

/** Kept in the browser too, so that the first paint already has the right colours. */
function cached(): ThemeChoice {
  try {
    const text = localStorage.getItem(KEY);
    return isChoice(text) ? text : "system";
  } catch {
    return "system";
  }
}

let choice: ThemeChoice = cached();
let shown: Theme | null = null;

function resolved(): Theme {
  if (choice !== "system") return choice;
  return light.matches ? "light" : "dark";
}

function apply(): void {
  const theme = resolved();
  if (theme === shown) return;
  const first = shown === null;
  shown = theme;
  document.documentElement.dataset.theme = theme;
  if (!first) for (const listener of listeners) listener();
}

/** The title bar of the window follows the choice; the system decides for "system". */
function applyWindow(): void {
  try {
    getCurrentWindow()
      .setTheme(choice === "system" ? null : choice)
      .catch((error) => console.error(error));
  } catch (error) {
    // Outside of Tauri, there is no window to change.
    console.error(error);
  }
}

/** Applies the cached choice at once, then the saved one. */
export async function initTheme(): Promise<void> {
  apply();
  applyWindow();
  light.addEventListener("change", () => {
    if (choice === "system") apply();
  });
  const saved = await settingsGet(KEY).catch(() => null);
  if (isChoice(saved) && saved !== choice) setTheme(saved, false);
}

export function themeChoice(): ThemeChoice {
  return choice;
}

export function setTheme(next: ThemeChoice, save = true): void {
  choice = next;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // Only the first paint uses it.
  }
  if (save) settingsSet(KEY, next).catch((error) => console.error(error));
  applyWindow();
  apply();
}

/** Called after the colours changed, for what drew them itself (charts, canvas). */
export function onThemeChange(listener: () => void): void {
  listeners.add(listener);
}

/** Colours shared by every chart, read from the current theme. */
export function chartColours(background = "transparent", text = "--texte-2"): DeepPartial<ChartOptions> {
  const cross = css("--texte-3");
  return {
    layout: {
      background: { type: ColorType.Solid, color: background },
      textColor: css(text),
    },
    grid: {
      vertLines: { color: css("--grille") },
      horzLines: { color: css("--grille") },
    },
    crosshair: {
      vertLine: { color: cross, style: LineStyle.Dashed },
      horzLine: { color: cross, style: LineStyle.Dashed },
    },
  };
}
