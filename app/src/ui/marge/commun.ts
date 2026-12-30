// What the three views of the margin page share: how a risk is written, and what is being tried.
import type { LimitStanding, Trial } from "../../api";
import { MASQUE, estDiscret } from "../../format";
import { node } from "../connexions/levier";

/** One decimal: enough for a percentage of risk. */
export const one = (value: number) =>
  // Without this, a zero could be written « −0,0 ».
  (Math.abs(value) < 0.05 ? 0 : value).toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }).replace("-", "−");
export const percent = (value: number | undefined) =>
  value === undefined ? "—" : estDiscret() ? MASQUE : `${one(value)} %`;
const plural = (count: number, word: string) => `${count} ${word}${count > 1 ? "s" : ""}`;

/** A number as it is typed (« 7 500,5 »); `NaN` when it is not one. */
export function read(text: string): number {
  const plain = text.replace(/[\s\u202f\u00a0]/g, "").replace("−", "-").replace(",", ".");
  return plain === "" ? NaN : Number(plain);
}

/** The same number in a field, without the thousands apart. */
export const write = (value: number) => String(value).replace(".", ",");

export function section(title: string, ...content: (Element | null)[]): HTMLElement {
  const created = node("section");
  created.append(node("h2", "", title), ...content.filter((part) => part !== null));
  return created;
}

export function chanceText(chance: number): string {
  if (chance === 0) return "moins de 1 sur 100";
  return `environ ${Math.max(1, Math.round(chance))} sur 100`;
}

/** The verdict, which only comes from the limits of the person. */
export function verdict(standings: LimitStanding[], withoutStop: number): HTMLElement {
  if (estDiscret()) return node("p", "verdict", "Ton risque");
  const count = (standing: LimitStanding) => standings.filter((other) => other === standing).length;
  const over = count("OVER");
  if (over > 0) return node("p", "verdict baisse", `${plural(over, "limite")} dépassée${over > 1 ? "s" : ""}`);
  if (count("UNSURE") > 0) {
    return node("p", "verdict laiton", `${plural(withoutStop, "position")} sans stop : ton risque n'est pas borné`);
  }
  if (count("UNSET") === standings.length) {
    return node("p", "verdict", "Fixe tes limites pour savoir si tu prends trop de risque");
  }
  return node("p", "verdict hausse", count("UNSET") > 0 ? "Tu respectes les limites que tu as fixées" : "Tu es dans tes limites");
}

/** What is tried on an account, as it is typed. Lost when Vigie closes. */
export interface Attempt {
  kept: Record<string, number>;
  epic: string;
  side: "BUY" | "SELL";
  size: string;
  stop: string;
  included: boolean;
  /** « Prévoir » shows the trial instead of the account. */
  shown: boolean;
}

const attempts = new Map<string, Attempt>();

export function attemptOf(account: string): Attempt {
  let found = attempts.get(account);
  if (!found) {
    found = { kept: {}, epic: "", side: "BUY", size: "", stop: "", included: false, shown: false };
    attempts.set(account, found);
  }
  return found;
}

export const isChanged = (attempt: Attempt) =>
  (attempt.included && attempt.epic !== "") || Object.values(attempt.kept).some((part) => part !== 100);

/** The same, as the core reads it. A stop that cannot be read is a wrong one, not none. */
export function trialOf(attempt: Attempt): Trial {
  const trial: Trial = { kept: { ...attempt.kept } };
  if (attempt.epic) {
    const size = read(attempt.size);
    const stop = read(attempt.stop);
    trial.added = { epic: attempt.epic, side: attempt.side, included: attempt.included };
    if (Number.isFinite(size)) trial.added.size = size;
    if (attempt.stop.trim()) trial.added.stop = Number.isFinite(stop) ? stop : -1;
  }
  return trial;
}

/** A drawing made of numbers only: no text of a broker ever goes in it. */
export function drawing(width: number, height: number, label: string, content: string): SVGSVGElement {
  const created = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  created.setAttribute("viewBox", `0 0 ${width} ${height}`);
  created.setAttribute("role", "img");
  created.setAttribute("aria-label", label);
  created.classList.add("dessin-marge");
  created.innerHTML = content;
  return created;
}

/** Runs the last of the calls made while one is under way, and drops those between. */
export function lastOnly(work: () => Promise<void>): () => void {
  let running = false;
  let again = false;
  const run = async () => {
    if (running) {
      again = true;
      return;
    }
    running = true;
    do {
      again = false;
      try {
        await work();
      } catch (error) {
        console.error(error);
      }
    } while (again);
    running = false;
  };
  return () => void run();
}
