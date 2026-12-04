import type { Group } from "../api";

const SVG = "http://www.w3.org/2000/svg";
const GREY = "var(--texte-3)";
/** Colours of the theme, in the order that keeps neighbours apart. */
const SLOTS = 8;
/** What is not a category of its own stays grey. */
const KEEP_GREY = new Set([
  "Autres",
  "Non classé",
  "ETF (sans détail)",
  "Autres actifs",
  "Autres pays",
  "ETF (pays non communiqués)",
]);

export interface Slice {
  label: string;
  value: number;
  pct: number;
  colour: string;
}

export interface Pie {
  /** Colour of each group, in the order of the groups. */
  colours: string[];
  /** The slices: past the eight colours, the smallest groups are one grey slice. */
  slices: Slice[];
  /** Slice of each group. */
  sliceOf: number[];
}

/** `fixed` gives its own colour to a group, as to the accounts. */
export function share(groups: Group[], fixed: Record<string, string> | null): Pie {
  let used = 0;
  const colours = groups.map((group) => {
    if (fixed) return fixed[group.label] ?? GREY;
    if (KEEP_GREY.has(group.label) || used >= SLOTS) return GREY;
    used += 1;
    return `var(--part-${used})`;
  });
  const folded = groups.filter((group, index) => colours[index] === GREY && !KEEP_GREY.has(group.label));
  const slices: Slice[] = [];
  const rest: Slice = { label: "", value: 0, pct: 0, colour: GREY };
  const sliceOf = groups.map((group, index) => {
    if (folded.length > 1 && (folded.includes(group) || group.label === "Autres")) {
      rest.value += group.value;
      rest.pct += group.pct;
      return -1;
    }
    slices.push({ label: group.label, value: group.value, pct: group.pct, colour: colours[index] });
    return slices.length - 1;
  });
  if (folded.length > 1) {
    rest.label = `Autres (voir la liste)`;
    slices.push(rest);
  }
  return { colours, slices, sliceOf: sliceOf.map((at) => (at < 0 ? slices.length - 1 : at)) };
}

/** The point of the circle of radius 1 at this part of a turn, from the top, clockwise. */
function point(turn: number): string {
  const angle = turn * 2 * Math.PI;
  return `${Math.sin(angle).toFixed(5)} ${(-Math.cos(angle)).toFixed(5)}`;
}

/** The pie, one path (or circle, when alone) per slice, in the order of `slices`. */
export function drawPie(slices: Slice[]): { svg: SVGSVGElement; parts: SVGElement[] } {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "-1.04 -1.04 2.08 2.08");
  svg.setAttribute("role", "img");
  svg.setAttribute(
    "aria-label",
    slices.map((slice) => `${slice.label} ${Math.round(slice.pct)} %`).join(", "),
  );
  const total = slices.reduce((sum, slice) => sum + slice.value, 0);
  let from = 0;
  const parts = slices.map((slice) => {
    const turn = total > 0 ? slice.value / total : 0;
    const alone = turn > 0.99999;
    const part = document.createElementNS(SVG, alone ? "circle" : "path");
    if (alone) {
      part.setAttribute("r", "1");
    } else {
      const large = turn > 0.5 ? 1 : 0;
      part.setAttribute("d", `M0 0 L${point(from)} A1 1 0 ${large} 1 ${point(from + turn)} Z`);
    }
    part.style.fill = slice.colour;
    from += turn;
    svg.appendChild(part);
    return part;
  });
  return { svg, parts };
}
