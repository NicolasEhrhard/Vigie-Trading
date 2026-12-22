import { brokerNow, catalogueList, connectionsList, onConnectionsChanged, type ConnectionsView } from "./api";

/**
 * Whether a source of prices in real time answers (PLAN-8 D5). The screens read this, never the
 * state of a given broker. The name is that of the connection that carries the source, to say
 * what is missing.
 */
let live = false;
let name = "";
const listeners = new Set<(live: boolean) => void>();
let latest: ConnectionsView | null = null;
const viewListeners = new Set<(view: ConnectionsView) => void>();

export const marketLive = () => live;

/** Whether the broker of the pages gives no price: theirs come from the public market, delayed. */
export const delayedPrices = () =>
  latest?.connections.find((card) => card.id === brokerNow())?.capabilities.livePrices === false;

/** Whether prices can come for the pages: from the source in real time, or from the market. */
export const pricesCome = () => live || delayedPrices();

/** Whether the list of what is watched can change: Vigie keeps it for a broker without prices. */
export const listCanChange = pricesCome;

/** Name of the broker of the pages. */
export const brokerName = () =>
  latest?.connections.find((card) => card.id === brokerNow())?.brokerName ?? "Trade Republic";

/** Where the gains of the broker of the pages take their prices. */
export const priceSource = () => (delayedPrices() ? "cours Yahoo, différés" : `prix ${brokerName()}`);

/** Name of the connection that carries the source of the market; empty while unknown. */
export const marketName = () => name;

/** The connections as they were read last; null before the first reading. */
export const connectionsNow = () => latest;

/** Told each time the connections were read again. */
export function onConnectionsView(handler: (view: ConnectionsView) => void): void {
  viewListeners.add(handler);
}

/** Whether Vigie holds an account of any connection. */
export const hasAccounts = () =>
  latest === null || latest.connections.some((card) => card.accounts.length > 0);

/** Told when the source of the market starts or stops answering. */
export function onMarketChange(handler: (live: boolean) => void): void {
  listeners.add(handler);
}

/** Reads the connections again. */
export async function refreshConnections(): Promise<void> {
  const view = await connectionsList();
  let carrier = view.connections.find((card) => card.capabilities.livePrices)?.brokerName;
  // Without a card (nothing set up yet), the catalogue says who could carry it.
  if (!carrier) {
    carrier = (await catalogueList()).find((entry) => entry.capabilities.livePrices)?.name;
  }
  name = carrier ?? "";
  latest = view;
  for (const handler of viewListeners) handler(view);
  if (view.marketLive === live) return;
  live = view.marketLive;
  for (const handler of listeners) handler(live);
}

/** Reads the state once, then follows it. Resolves once the first reading is done. */
export async function startMarket(): Promise<void> {
  const report = (error: unknown) => console.error(error);
  await onConnectionsChanged(() => void refreshConnections().catch(report));
  await refreshConnections().catch(report);
}

/** The sentence of the screens that need the source, when it does not answer. */
export const NEEDS_CONNECTION = "Demande une connexion à jour.";
