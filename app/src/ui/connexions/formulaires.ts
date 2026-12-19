import { createIgForm } from "./ig";
import { createTradeRepublicForm } from "./tradeRepublic";

/** What the view of the connections asks of the form of a broker. */
export interface ConnectionForm {
  /** The form itself: hidden while it has no step to show. */
  element: HTMLElement;
  /** Whether a step is waiting for the person. */
  hasStep(): boolean;
  /**
   * The person asks for the form (« Ajouter », « Se connecter »): a form that does not follow a
   * session of its own shows itself here.
   */
  show?(): void;
}

export interface FormHooks {
  /** The form shows another step, or none. */
  onChange(): void;
}

/**
 * The only table that tells a broker of the catalogue from its form of connection. A broker
 * without a form here cannot be set up from the view yet.
 */
const FORMS: Record<string, (hooks: FormHooks) => ConnectionForm> = {
  TRADE_REPUBLIC: createTradeRepublicForm,
  IG: createIgForm,
};

/** Whether the catalogue code has a form of connection. */
export const hasForm = (code: string): boolean => code in FORMS;

/** Builds the form of a broker; the caller checked `hasForm`. */
export const createForm = (code: string, hooks: FormHooks): ConnectionForm => FORMS[code](hooks);
