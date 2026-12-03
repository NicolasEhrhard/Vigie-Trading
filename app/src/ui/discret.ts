import { settingsGet, settingsSet } from "../api";
import { estDiscret, setDiscret } from "../format";

const KEY = "ui.discret";
const SVG = "http://www.w3.org/2000/svg";

/** An eye of 16 px, crossed out when the amounts are hidden. */
function eye(crossed: boolean): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("width", "16");
  svg.setAttribute("height", "16");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.4");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("aria-hidden", "true");
  const shapes: [string, Record<string, string>][] = [
    ["path", { d: "M1.5 8C3 5 5.3 3.5 8 3.5S13 5 14.5 8C13 11 10.7 12.5 8 12.5S3 11 1.5 8Z" }],
    ["circle", { cx: "8", cy: "8", r: "2.2" }],
  ];
  if (crossed) shapes.push(["path", { d: "M2.5 13.5 13.5 2.5" }]);
  for (const [tag, attributes] of shapes) {
    const shape = document.createElementNS(SVG, tag);
    for (const [name, value] of Object.entries(attributes)) shape.setAttribute(name, value);
    svg.appendChild(shape);
  }
  return svg;
}

/**
 * The discreet mode (§ 5.1 of PLAN-3): the D key or the eye of the top bar hides the amounts of the
 * user. `load` must run before anything is drawn.
 */
export function createDiscret(refreshAll: () => void) {
  const button = document.querySelector<HTMLButtonElement>("#discret")!;

  function show(): void {
    const on = estDiscret();
    document.body.classList.toggle("discret", on);
    button.setAttribute("aria-pressed", String(on));
    button.title = on ? "Afficher les montants (D)" : "Masquer les montants (D)";
    button.replaceChildren(eye(on));
  }

  /** The core reads this copy for the tooltip and the menu of the tray. */
  function save(): void {
    settingsSet(KEY, estDiscret() ? "1" : "0").catch((error: unknown) => console.error(error));
  }

  function toggle(): void {
    setDiscret(!estDiscret());
    show();
    save();
    refreshAll();
  }

  button.addEventListener("click", toggle);

  return {
    async load(): Promise<void> {
      setDiscret((await settingsGet(KEY)) === "1");
      show();
      save();
    },
    toggle,
    /** Chosen from the menu of the tray: applied as a press on D. */
    apply(on: boolean): void {
      if (on !== estDiscret()) toggle();
    },
  };
}
