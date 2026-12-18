import { catalogueList, connectionsList, onConnectionsChanged } from "./api";

/**
 * Whether a source of prices in real time answers (PLAN-8 D5). The screens read this, never the
 * state of a given broker. The name is that of the connection that carries the source, to say
 * what is missing.
 */
let live = false;
let name = "";
const listeners = new Set<(live: boolean) => void>();

export const marketLive = () => live;

/** Name of the connection that carries the source of the market; empty while unknown. */
export const marketName = () => name;

/** Told when the source of the market starts or stops answering. */
export function onMarketChange(handler: (live: boolean) => void): void {
  listeners.add(handler);
}

async function read(): Promise<void> {
  const view = await connectionsList();
  let carrier = view.connections.find((card) => card.capabilities.livePrices)?.brokerName;
  // Without a card (nothing set up yet), the catalogue says who could carry it.
  if (!carrier) {
    carrier = (await catalogueList()).find((entry) => entry.capabilities.livePrices)?.name;
  }
  name = carrier ?? "";
  if (view.marketLive === live) return;
  live = view.marketLive;
  for (const handler of listeners) handler(live);
}

/** Reads the state once, then follows it. Resolves once the first reading is done. */
export async function startMarket(): Promise<void> {
  const report = (error: unknown) => console.error(error);
  await onConnectionsChanged(() => void read().catch(report));
  await read().catch(report);
}

/** The sentence of the screens that need the source, when it does not answer. */
export const NEEDS_CONNECTION = "Demande une connexion à jour.";
