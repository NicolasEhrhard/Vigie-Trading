// How each drawing is painted on the pane of the prices, and how its handles move.
// Everything here is in pixels of the pane (CSS pixels), from its top left corner.
import type { Candle } from "../api";
import { nombre, pct } from "../format";
import type { Drawing, Pt } from "./dessinsCatalogue";

/** From the time of a point to its place among the candles, and back. */
export class Timeline {
  readonly ts: number[];
  /** Seconds between two candles, to go past the first or the last one. */
  readonly step: number;

  constructor(candles: Candle[]) {
    this.ts = candles.map((candle) => candle.t);
    const gaps: number[] = [];
    for (let index = Math.max(1, this.ts.length - 200); index < this.ts.length; index++) {
      gaps.push(this.ts[index] - this.ts[index - 1]);
    }
    gaps.sort((a, b) => a - b);
    this.step = gaps[gaps.length >> 1] || 86_400;
  }

  /** The logical index, with a fraction between two candles. */
  toLogical(t: number): number {
    const { ts, step } = this;
    const last = ts.length - 1;
    if (t <= ts[0]) return (t - ts[0]) / step;
    if (t >= ts[last]) return last + (t - ts[last]) / step;
    let low = 0;
    let high = last;
    while (high - low > 1) {
      const middle = (low + high) >> 1;
      if (ts[middle] <= t) low = middle;
      else high = middle;
    }
    return low + (t - ts[low]) / (ts[high] - ts[low]);
  }

  toTime(logical: number): number {
    const { ts, step } = this;
    const last = ts.length - 1;
    if (logical <= 0) return ts[0] + logical * step;
    if (logical >= last) return ts[last] + (logical - last) * step;
    const low = Math.floor(logical);
    return ts[low] + (logical - low) * (ts[low + 1] - ts[low]);
  }
}

export interface View {
  /** Width and height of the pane. */
  w: number;
  h: number;
  x(t: number): number;
  y(p: number): number | null;
  /** Logical index under a pixel. */
  logical(x: number): number;
  price(y: number): number | null;
  timeline: Timeline;
  up: string;
  down: string;
  background: string;
  text: string;
  /** « 3 j », « 5 h » */
  duration(seconds: number): string;
}

export interface Shape {
  stroke: Path2D;
  fill: Path2D | null;
}

interface XY {
  x: number;
  y: number;
}

const FONT = "'Barlow Semi Condensed', Barlow, sans-serif";
export const FIB_LEVELS = [0, 0.236, 0.382, 0.5, 0.618, 0.786, 1, 1.618, 2.618];
export const FIBEXT_LEVELS = [0, 0.382, 0.618, 1, 1.272, 1.618, 2, 2.618];
const FIB_COLOURS = ["#8791a1", "#e5484d", "#f08c3a", "#2fb67c", "#2bb3c0", "#3987e5", "#8791a1", "#9085e9", "#e255a1"];

export const alpha = (hex: string, opacity: number) =>
  `${hex}${Math.round(opacity * 255).toString(16).padStart(2, "0")}`;

/** Black or white, whichever reads better on this colour. */
export function contrast(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
  return 0.299 * r + 0.587 * g + 0.114 * b > 150 ? "#111111" : "#ffffff";
}

function dash(ctx: CanvasRenderingContext2D, style: number, width: number): void {
  ctx.setLineDash(style === 1 ? [width * 4, width * 3] : style === 2 ? [width, width * 2.5] : []);
}

/** A line through two points, made long enough to leave the pane on the chosen sides. */
function extend(a: XY, b: XY, back: boolean, forward: boolean, v: View): [XY, XY] {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length = Math.hypot(dx, dy);
  if (length < 1e-6) return [a, b];
  const far = ((v.w + v.h) * 4) / length;
  return [
    back ? { x: a.x - dx * far, y: a.y - dy * far } : a,
    forward ? { x: b.x + dx * far, y: b.y + dy * far } : b,
  ];
}

interface LabelStyle {
  align?: CanvasTextAlign;
  base?: "top" | "middle" | "bottom";
  colour: string;
  background?: string;
  size?: number;
  bold?: boolean;
}

/** A text, on a rounded box when it has a background; its box goes into `hit`. */
function label(ctx: CanvasRenderingContext2D, lines: string[], x: number, y: number, style: LabelStyle, hit?: Path2D): void {
  const size = style.size ?? 12;
  ctx.save();
  ctx.setLineDash([]);
  ctx.font = `${style.bold ? 600 : 400} ${size}px ${FONT}`;
  const pad = style.background ? 5 : 0;
  const height = size * 1.25;
  const width = Math.max(...lines.map((line) => ctx.measureText(line).width));
  const boxWidth = width + pad * 2;
  const boxHeight = height * lines.length + pad * 2 - (size * 0.25);
  const align = style.align ?? "left";
  const left = align === "center" ? x - boxWidth / 2 : align === "right" ? x - boxWidth : x;
  const base = style.base ?? "middle";
  const top = base === "middle" ? y - boxHeight / 2 : base === "bottom" ? y - boxHeight : y;
  if (style.background) {
    ctx.fillStyle = style.background;
    ctx.beginPath();
    ctx.roundRect(left, top, boxWidth, boxHeight, 4);
    ctx.fill();
  }
  hit?.rect(left, top, boxWidth, boxHeight);
  ctx.fillStyle = style.colour;
  ctx.textBaseline = "top";
  ctx.textAlign = "left";
  lines.forEach((line, index) => ctx.fillText(line, left + pad, top + pad + index * height));
  ctx.restore();
}

/** An arrow head at `to`, coming from `from`. */
function head(path: Path2D, from: XY, to: XY, size: number): void {
  const angle = Math.atan2(to.y - from.y, to.x - from.x);
  for (const turn of [-0.45, 0.45]) {
    path.moveTo(to.x, to.y);
    path.lineTo(to.x - size * Math.cos(angle + turn), to.y - size * Math.sin(angle + turn));
  }
}

/** The price on the line from `a` to `b`, at the time of `at`; used by the channel. */
export function priceOnLine(a: Pt, b: Pt, at: number, timeline: Timeline): number {
  const la = timeline.toLogical(a.t);
  const lb = timeline.toLogical(b.t);
  if (Math.abs(lb - la) < 1e-9) return a.p;
  return a.p + ((b.p - a.p) * (timeline.toLogical(at) - la)) / (lb - la);
}

/** Paints one drawing and returns what a click can hit; null when it cannot be placed. */
export function paint(ctx: CanvasRenderingContext2D, d: Drawing, v: View): Shape | null {
  const pts: XY[] = [];
  for (const point of d.points) {
    const y = v.y(point.p);
    if (y === null) return null;
    pts.push({ x: v.x(point.t), y });
  }
  const stroke = new Path2D();
  let fill: Path2D | null = null;
  const [a, b, c] = pts;
  ctx.lineWidth = d.width;
  ctx.strokeStyle = d.color;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  dash(ctx, d.style, d.width);
  const draw = () => ctx.stroke(stroke);

  switch (d.kind) {
    case "trend":
    case "ray":
    case "extended":
    case "arrow": {
      if (!b) break;
      const [from, to] = extend(a, b, d.kind === "extended", d.kind !== "trend" && d.kind !== "arrow", v);
      stroke.moveTo(from.x, from.y);
      stroke.lineTo(to.x, to.y);
      if (d.kind === "arrow") head(stroke, a, b, 8 + d.width * 2);
      draw();
      break;
    }
    case "hline":
      stroke.moveTo(0, a.y);
      stroke.lineTo(v.w, a.y);
      draw();
      if (d.text) label(ctx, [d.text], 8, a.y - 3, { colour: d.color, base: "bottom" });
      break;
    case "hray":
      stroke.moveTo(a.x, a.y);
      stroke.lineTo(v.w, a.y);
      draw();
      break;
    case "vline":
      stroke.moveTo(a.x, 0);
      stroke.lineTo(a.x, v.h);
      draw();
      break;
    case "channel": {
      if (!b) break;
      const shift = c ? c.y - a.y : 0;
      const [s1, e1] = [a, b];
      const [s2, e2] = [{ x: a.x, y: a.y + shift }, { x: b.x, y: b.y + shift }];
      fill = new Path2D();
      fill.moveTo(s1.x, s1.y);
      fill.lineTo(e1.x, e1.y);
      fill.lineTo(e2.x, e2.y);
      fill.lineTo(s2.x, s2.y);
      fill.closePath();
      ctx.fillStyle = alpha(d.color, 0.1);
      ctx.fill(fill);
      stroke.moveTo(s1.x, s1.y);
      stroke.lineTo(e1.x, e1.y);
      if (c) {
        stroke.moveTo(s2.x, s2.y);
        stroke.lineTo(e2.x, e2.y);
      }
      draw();
      if (c) {
        ctx.save();
        ctx.lineWidth = 1;
        ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.moveTo(a.x, a.y + shift / 2);
        ctx.lineTo(b.x, b.y + shift / 2);
        ctx.stroke();
        ctx.restore();
      }
      break;
    }
    case "fib":
    case "fibext": {
      if (!b) break;
      const ext = d.kind === "fibext";
      const levels = ext ? FIBEXT_LEVELS : FIB_LEVELS;
      // The guide: from the first point to the second (and the third).
      ctx.save();
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.strokeStyle = d.color;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      if (ext && c) ctx.lineTo(c.x, c.y);
      ctx.stroke();
      ctx.restore();
      stroke.moveTo(a.x, a.y);
      stroke.lineTo(b.x, b.y);
      if (ext && !c) break;
      const [A, B] = d.points;
      const origin = ext ? d.points[2] : B;
      const span = ext ? B.p - A.p : A.p - B.p;
      const left = ext ? c!.x : Math.min(a.x, b.x);
      const right = ext ? c!.x + Math.max(Math.abs(b.x - a.x), 60) : Math.max(a.x, b.x);
      let previous: number | null = null;
      levels.forEach((level, index) => {
        const price = origin.p + span * level;
        const y = v.y(price);
        if (y === null) return;
        const colour = FIB_COLOURS[index % FIB_COLOURS.length];
        if (previous !== null) {
          ctx.fillStyle = alpha(colour, 0.08);
          ctx.fillRect(left, Math.min(previous, y), right - left, Math.abs(y - previous));
        }
        previous = y;
        ctx.save();
        ctx.strokeStyle = colour;
        ctx.lineWidth = d.width;
        dash(ctx, d.style, d.width);
        ctx.beginPath();
        ctx.moveTo(left, y);
        ctx.lineTo(right, y);
        ctx.stroke();
        ctx.restore();
        stroke.moveTo(left, y);
        stroke.lineTo(right, y);
        label(ctx, [`${level} (${nombre(price)})`], left + 4, y - 2, { colour, base: "bottom" });
      });
      break;
    }
    case "rect":
    case "ellipse": {
      if (!b) break;
      const [x, y] = [Math.min(a.x, b.x), Math.min(a.y, b.y)];
      const [w, h] = [Math.abs(b.x - a.x), Math.abs(b.y - a.y)];
      if (d.kind === "rect") stroke.rect(x, y, w, h);
      else stroke.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, Math.PI * 2);
      fill = stroke;
      ctx.fillStyle = alpha(d.color, 0.14);
      ctx.fill(fill);
      draw();
      break;
    }
    case "triangle": {
      if (!b) break;
      stroke.moveTo(a.x, a.y);
      stroke.lineTo(b.x, b.y);
      if (c) {
        stroke.lineTo(c.x, c.y);
        stroke.closePath();
        fill = stroke;
        ctx.fillStyle = alpha(d.color, 0.14);
        ctx.fill(fill);
      }
      draw();
      break;
    }
    case "brush":
      stroke.moveTo(a.x, a.y);
      for (const point of pts.slice(1)) stroke.lineTo(point.x, point.y);
      draw();
      break;
    case "text": {
      fill = new Path2D();
      const size = d.size ?? 14;
      const lines = (d.text || "Texte").split("\n");
      label(ctx, lines, a.x, a.y, { colour: d.color, base: "top", size, bold: true }, fill);
      break;
    }
    case "pricelabel": {
      fill = new Path2D();
      stroke.moveTo(a.x, a.y);
      stroke.lineTo(a.x + 10, a.y - 14);
      ctx.setLineDash([]);
      ctx.lineWidth = 1;
      draw();
      ctx.fillStyle = d.color;
      ctx.beginPath();
      ctx.arc(a.x, a.y, 2.5, 0, Math.PI * 2);
      ctx.fill();
      label(ctx, [nombre(d.points[0].p)], a.x + 10, a.y - 14, {
        colour: contrast(d.color),
        background: d.color,
        base: "bottom",
        bold: true,
      }, fill);
      break;
    }
    case "pricerange":
    case "daterange":
    case "datepricerange": {
      if (!b) break;
      const [A, B] = d.points;
      const [x, y] = [Math.min(a.x, b.x), Math.min(a.y, b.y)];
      const [w, h] = [Math.abs(b.x - a.x), Math.abs(b.y - a.y)];
      const rising = B.p >= A.p;
      const colour = d.kind === "daterange" ? d.color : rising ? d.color : v.down;
      fill = new Path2D();
      fill.rect(x, y, w, h);
      ctx.fillStyle = alpha(colour, 0.14);
      ctx.fill(fill);
      ctx.strokeStyle = colour;
      ctx.setLineDash([]);
      const middle = { x: x + w / 2, y: y + h / 2 };
      if (d.kind !== "daterange") {
        stroke.moveTo(middle.x, a.y);
        stroke.lineTo(middle.x, b.y);
        head(stroke, { x: middle.x, y: a.y }, { x: middle.x, y: b.y }, 7);
      }
      if (d.kind !== "pricerange") {
        stroke.moveTo(a.x, middle.y);
        stroke.lineTo(b.x, middle.y);
        head(stroke, { x: a.x, y: middle.y }, { x: b.x, y: middle.y }, 7);
      }
      draw();
      const lines: string[] = [];
      if (d.kind !== "daterange") {
        lines.push(`${nombre(B.p - A.p)} (${pct((B.p / A.p - 1) * 100)})`);
      }
      if (d.kind !== "pricerange") {
        const bars = Math.round(v.timeline.toLogical(B.t) - v.timeline.toLogical(A.t));
        lines.push(`${bars} barre${Math.abs(bars) > 1 ? "s" : ""}, ${v.duration(Math.abs(B.t - A.t))}`);
      }
      const below = d.kind === "daterange" ? true : !rising;
      label(ctx, lines, middle.x, below ? y + h + 6 : y - 6, {
        colour: contrast(colour),
        background: colour,
        align: "center",
        base: below ? "top" : "bottom",
      }, fill);
      break;
    }
    case "long":
    case "short": {
      if (!b || !c) break;
      const [E, T, S] = d.points;
      const left = Math.min(a.x, b.x);
      const width = Math.max(Math.abs(b.x - a.x), 4);
      const target = new Path2D();
      target.rect(left, Math.min(a.y, b.y), width, Math.abs(b.y - a.y));
      const stop = new Path2D();
      stop.rect(left, Math.min(a.y, c.y), width, Math.abs(c.y - a.y));
      ctx.fillStyle = alpha(v.up, 0.2);
      ctx.fill(target);
      ctx.fillStyle = alpha(v.down, 0.2);
      ctx.fill(stop);
      fill = new Path2D();
      fill.addPath(target);
      fill.addPath(stop);
      ctx.setLineDash([]);
      ctx.lineWidth = 1;
      ctx.strokeStyle = v.text;
      stroke.moveTo(left, a.y);
      stroke.lineTo(left + width, a.y);
      draw();
      const gain = ((T.p - E.p) / E.p) * 100;
      const loss = ((S.p - E.p) / E.p) * 100;
      const ratio = Math.abs(T.p - E.p) / Math.max(Math.abs(E.p - S.p), 1e-12);
      const centre = left + width / 2;
      const targetAbove = b.y < a.y;
      label(ctx, [`Objectif ${nombre(T.p)} (${pct(gain)})`], centre, targetAbove ? Math.min(a.y, b.y) - 4 : Math.max(a.y, b.y) + 4, {
        colour: contrast(v.up),
        background: v.up,
        align: "center",
        base: targetAbove ? "bottom" : "top",
      });
      label(ctx, [`Stop ${nombre(S.p)} (${pct(loss)})`], centre, targetAbove ? Math.max(a.y, c.y) + 4 : Math.min(a.y, c.y) - 4, {
        colour: contrast(v.down),
        background: v.down,
        align: "center",
        base: targetAbove ? "top" : "bottom",
      });
      label(ctx, [`Entrée ${nombre(E.p)} · ratio ${nombre(ratio)}`], centre, a.y, {
        colour: v.text,
        background: alpha(v.background, 0.85),
        align: "center",
      });
      break;
    }
  }
  return { stroke, fill };
}

/** Where the handles of a drawing are, in the order `moveHandle` knows them. */
export function handles(d: Drawing, v: View): XY[] {
  const at = (point: Pt): XY | null => {
    const y = v.y(point.p);
    return y === null ? null : { x: v.x(point.t), y };
  };
  const points = d.points;
  let list: (XY | null)[];
  switch (d.kind) {
    case "rect":
    case "ellipse":
    case "pricerange":
    case "daterange":
    case "datepricerange":
      list = [
        at(points[0]),
        at(points[1]),
        at({ t: points[0].t, p: points[1].p }),
        at({ t: points[1].t, p: points[0].p }),
      ];
      break;
    case "brush":
      list = [];
      break;
    case "hline": {
      // In the middle of the pane, where it is easy to take.
      const y = v.y(points[0].p);
      list = y === null ? [] : [{ x: v.w / 2, y }];
      break;
    }
    case "vline":
      list = [{ x: v.x(points[0].t), y: v.h / 2 }];
      break;
    default:
      list = points.map(at);
  }
  return list.filter((point): point is XY => point !== null);
}

/** Moves handle `index` of `d` (whose points before the move are `from`) to `to`. */
export function moveHandle(d: Drawing, from: Pt[], index: number, to: Pt, timeline: Timeline): void {
  const points = from.map((point) => ({ ...point }));
  switch (d.kind) {
    case "rect":
    case "ellipse":
    case "pricerange":
    case "daterange":
    case "datepricerange":
      if (index === 0 || index === 1) points[index] = to;
      else if (index === 2) {
        points[0].t = to.t;
        points[1].p = to.p;
      } else {
        points[1].t = to.t;
        points[0].p = to.p;
      }
      break;
    case "channel":
      if (index === 0) {
        const shift = points[2] ? points[2].p - points[0].p : 0;
        points[0] = to;
        if (points[2]) points[2] = { t: to.t, p: to.p + shift };
      } else if (index === 1) points[1] = to;
      else points[2] = channelPoint(points[0], points[1], to, timeline);
      break;
    case "long":
    case "short":
      if (index === 0) points[0] = to;
      else {
        points[index] = to;
        points[index === 1 ? 2 : 1].t = to.t;
      }
      break;
    case "hline":
      points[0] = { t: points[0].t, p: to.p };
      break;
    case "vline":
      points[0] = { t: to.t, p: points[0].p };
      break;
    default:
      points[index] = to;
  }
  d.points = points;
}

/** The third point of a channel: at the time of its start, shifted like the cursor from the line. */
export function channelPoint(a: Pt, b: Pt, cursor: Pt, timeline: Timeline): Pt {
  return { t: a.t, p: a.p + cursor.p - priceOnLine(a, b, cursor.t, timeline) };
}
