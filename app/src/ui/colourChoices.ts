import { safeColour, SWATCHES } from "../indicatorCatalog";

/** Swatches, a free colour and a way back to the theme's colour; `null` means the theme's. */
export function colourChoices(
  label: string,
  chosen: string | undefined,
  shown: string | undefined,
  pick: (colour: string | null) => void,
): HTMLElement {
  const choices = document.createElement("div");
  choices.className = "teintes";
  for (const swatch of SWATCHES) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "teinte";
    button.style.background = swatch;
    button.setAttribute("aria-label", `Couleur ${swatch}`);
    button.setAttribute("aria-pressed", String(chosen?.toLowerCase() === swatch));
    button.addEventListener("click", () => pick(swatch));
    choices.appendChild(button);
  }
  const free = document.createElement("input");
  free.type = "color";
  free.value = chosen ?? safeColour(shown) ?? "#3987e5";
  free.title = "Autre couleur";
  free.setAttribute("aria-label", `Autre couleur, ${label}`);
  free.addEventListener("change", () => pick(free.value));
  choices.appendChild(free);
  if (chosen) {
    const reset = document.createElement("button");
    reset.type = "button";
    reset.className = "teinte auto";
    reset.textContent = "↺";
    reset.title = "Revenir à la couleur du thème";
    reset.setAttribute("aria-label", "Revenir à la couleur du thème");
    reset.addEventListener("click", () => pick(null));
    choices.appendChild(reset);
  }
  return choices;
}
