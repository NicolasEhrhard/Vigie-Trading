// The drawing tools of the main chart: what each one is, how many clicks it takes, its icon.

export const KINDS = [
  "trend",
  "ray",
  "extended",
  "arrow",
  "hline",
  "hray",
  "vline",
  "channel",
  "fib",
  "fibext",
  "rect",
  "ellipse",
  "triangle",
  "brush",
  "text",
  "pricelabel",
  "pricerange",
  "daterange",
  "datepricerange",
  "long",
  "short",
] as const;
export type Kind = (typeof KINDS)[number];

/** A point of a drawing: a unix time in seconds and a price, so that it survives zoom and units. */
export interface Pt {
  t: number;
  p: number;
}

/** 0 solid, 1 dashed, 2 dotted. */
export type Dash = 0 | 1 | 2;

export interface Drawing {
  id: string;
  kind: Kind;
  points: Pt[];
  /** #rrggbb */
  color: string;
  width: number;
  style: Dash;
  text?: string;
  /** Size of the text, in pixels. */
  size?: number;
  locked?: boolean;
}

export interface Tool {
  kind: Kind;
  label: string;
  /** Clicks to place it; 0 is drawn freehand. */
  clicks: number;
  icon: string;
  /** Alt + this key chooses it. */
  key?: string;
}

const tool = (kind: Kind, label: string, clicks: number, icon: string, key?: string): Tool => ({
  kind,
  label,
  clicks,
  icon,
  key,
});

const dot = (x: number, y: number) => `<circle cx="${x}" cy="${y}" r="1.9" fill="currentColor"/>`;

export const TOOLS: Record<Kind, Tool> = {
  trend: tool("trend", "Ligne de tendance", 2, `<path d="M5 19 19 5"/>${dot(5, 19)}${dot(19, 5)}`, "t"),
  ray: tool("ray", "Rayon", 2, `<path d="M5 19 22 2"/>${dot(5, 19)}${dot(12, 12)}`),
  extended: tool("extended", "Ligne étendue", 2, `<path d="M2 22 22 2"/>${dot(8, 16)}${dot(16, 8)}`),
  arrow: tool("arrow", "Flèche", 2, `<path d="M5 19 18 6M11 6h7v7"/>`),
  hline: tool("hline", "Ligne horizontale", 1, `<path d="M2 12h20"/>${dot(12, 12)}`, "h"),
  hray: tool("hray", "Rayon horizontal", 1, `<path d="M8 12h14"/>${dot(8, 12)}`),
  vline: tool("vline", "Ligne verticale", 1, `<path d="M12 2v20"/>${dot(12, 12)}`, "v"),
  channel: tool(
    "channel",
    "Canal parallèle",
    3,
    `<path d="M3 14 14 3M10 21 21 10"/>${dot(3, 14)}${dot(14, 3)}${dot(21, 10)}`,
  ),
  fib: tool(
    "fib",
    "Retracement de Fibonacci",
    2,
    `<path d="M3 4h18M3 9h18M3 14h18M3 20h18"/><path d="M5 20 19 4" stroke-dasharray="2 2"/>`,
    "f",
  ),
  fibext: tool(
    "fibext",
    "Extension de Fibonacci",
    3,
    `<path d="M9 4h12M9 9h12M9 14h12"/><path d="M3 21l4-7 3 4" stroke-dasharray="2 2"/>`,
  ),
  rect: tool("rect", "Rectangle", 2, `<rect x="4" y="6" width="16" height="12" rx="1"/>`, "r"),
  ellipse: tool("ellipse", "Ellipse", 2, `<ellipse cx="12" cy="12" rx="9" ry="6.5"/>`),
  triangle: tool("triangle", "Triangle", 3, `<path d="M4 19 12 5l8 14Z"/>`),
  brush: tool("brush", "Pinceau", 0, `<path d="M3 17c3-6 5 2 8-3s4-6 7-4 3 4 3 4"/>`),
  text: tool("text", "Texte", 1, `<path d="M5 7V4h14v3M12 4v16M9 20h6"/>`),
  pricelabel: tool("pricelabel", "Étiquette de prix", 1, `<path d="M3 7h13l5 5-5 5H3Z"/><path d="M7 12h6"/>`),
  pricerange: tool(
    "pricerange",
    "Écart de prix",
    2,
    `<path d="M12 5v14M8.5 8.5 12 5l3.5 3.5M8.5 15.5 12 19l3.5-3.5M4 3h16M4 21h16"/>`,
  ),
  daterange: tool(
    "daterange",
    "Écart de dates",
    2,
    `<path d="M5 12h14M8.5 8.5 5 12l3.5 3.5M15.5 8.5 19 12l-3.5 3.5M3 4v16M21 4v16"/>`,
  ),
  datepricerange: tool(
    "datepricerange",
    "Écart de dates et de prix",
    2,
    `<rect x="3.5" y="3.5" width="17" height="17" rx="1"/><path d="M12 7v10M7 12h10"/>`,
  ),
  long: tool(
    "long",
    "Position acheteuse",
    1,
    `<rect x="3" y="4" width="18" height="9"/><rect x="3" y="13" width="18" height="6"/><path d="M9 10.5 12 7.5l3 3"/>`,
  ),
  short: tool(
    "short",
    "Position vendeuse",
    1,
    `<rect x="3" y="5" width="18" height="6"/><rect x="3" y="11" width="18" height="9"/><path d="M9 14l3 3 3-3"/>`,
  ),
};

export interface Group {
  id: string;
  label: string;
  tools: Kind[];
}

export const GROUPS: Group[] = [
  { id: "lignes", label: "Lignes", tools: ["trend", "ray", "extended", "arrow", "hline", "hray", "vline"] },
  { id: "fibo", label: "Fibonacci et canaux", tools: ["fib", "fibext", "channel"] },
  { id: "formes", label: "Formes", tools: ["rect", "ellipse", "triangle", "brush"] },
  { id: "texte", label: "Texte et étiquettes", tools: ["text", "pricelabel"] },
  {
    id: "mesures",
    label: "Mesures et positions",
    tools: ["pricerange", "daterange", "datepricerange", "long", "short"],
  },
];

export const ICONS = {
  cursor: `<path d="M12 3v18M3 12h18"/>`,
  magnet: `<path d="M6 4v8a6 6 0 0 0 12 0V4h-4v8a2 2 0 0 1-4 0V4Z"/><path d="M6 8h4M14 8h4"/>`,
  keep: `<path d="M4 20l1-4L15 6l3 3L8 19Z"/><path d="M13 8l3 3"/><path d="M17 15v5M14.5 17.5h5"/>`,
  lock: `<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>`,
  unlock: `<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.6-1.8"/>`,
  eye: `<path d="M2 12c2.2-4.4 5.6-6.5 10-6.5s7.8 2.1 10 6.5c-2.2 4.4-5.6 6.5-10 6.5S4.2 16.4 2 12Z"/><circle cx="12" cy="12" r="3"/>`,
  eyeOff: `<path d="M2 12c2.2-4.4 5.6-6.5 10-6.5s7.8 2.1 10 6.5c-2.2 4.4-5.6 6.5-10 6.5S4.2 16.4 2 12Z"/><circle cx="12" cy="12" r="3"/><path d="M4 20 20 4"/>`,
  trash: `<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>`,
  edit: `<path d="M4 20l1-4L16 5l3 3L8 19Z"/>`,
  solid: `<path d="M3 12h18"/>`,
  dashed: `<path d="M3 12h18" stroke-dasharray="4 3"/>`,
  dotted: `<path d="M3 12h18" stroke-dasharray="1.5 3"/>`,
  undo: `<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>`,
  redo: `<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>`,
};

/** An icon of 22 px drawn with the colour of the text. */
export function icon(inner: string, size = 22): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.5");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  // Constants of this file only.
  svg.innerHTML = inner;
  return svg;
}

/** What an older or damaged setting holds is dropped, not drawn. */
export function parseDrawings(text: string | null): Drawing[] {
  if (!text) return [];
  try {
    const list: unknown = JSON.parse(text);
    if (!Array.isArray(list)) return [];
    const finite = (value: unknown) => typeof value === "number" && Number.isFinite(value);
    return list.flatMap((item: Partial<Drawing>): Drawing[] => {
      if (!item || typeof item.id !== "string" || !KINDS.includes(item.kind as Kind)) return [];
      if (!Array.isArray(item.points) || !item.points.length) return [];
      if (!item.points.every((pt) => finite(pt?.t) && finite(pt?.p))) return [];
      // A text left empty, the app having closed while it was typed.
      if (item.kind === "text" && !item.text) return [];
      const color = typeof item.color === "string" && /^#[0-9a-f]{6}$/i.test(item.color) ? item.color : "#3987e5";
      const width = finite(item.width) ? Math.min(4, Math.max(1, Math.round(item.width!))) : 2;
      const style = item.style === 1 || item.style === 2 ? item.style : 0;
      return [
        {
          id: item.id,
          kind: item.kind as Kind,
          points: item.points.map(({ t, p }) => ({ t, p })),
          color,
          width,
          style,
          text: typeof item.text === "string" ? item.text.slice(0, 2000) : undefined,
          size: finite(item.size) ? Math.min(64, Math.max(8, item.size!)) : undefined,
          locked: item.locked === true || undefined,
        },
      ];
    });
  } catch {
    return [];
  }
}
