import { authLogin, authStatus, authSubmitCode, onStatus, type AuthStatus } from "../../api";
import { secretStore } from "../../platform";
import type { ConnectionForm, FormHooks } from "./formulaires";

const MARKUP = `
  <div class="carte">
    <h2>Connexion à Trade Republic</h2>
    <p class="erreur" role="alert"></p>
    <form data-etape="identifiants">
      <label>Numéro de téléphone<input name="phone" type="tel" value="+33" autocomplete="off" required></label>
      <label>Code PIN<input name="pin" type="password" inputmode="numeric" pattern="[0-9]{4}" maxlength="4" autocomplete="off" required></label>
      <button type="submit" class="principal">Se connecter</button>
      <p class="note">Ton numéro et ton code sont enregistrés dans ${secretStore}.</p>
    </form>
    <div data-etape="attente">
      <p>Confirme la connexion dans l'application Trade Republic sur ton téléphone.</p>
      <p class="restant num"></p>
    </div>
    <form data-etape="code">
      <label>Code de ton application d'authentification<input name="code" inputmode="numeric" autocomplete="off" required></label>
      <button type="submit" class="principal">Valider</button>
    </form>
    <button type="button" class="principal" data-etape="reessayer">Réessayer</button>
    <p class="note">Accès non officiel : Trade Republic ne documente pas cette interface, elle peut cesser de fonctionner à tout moment. Vigie ne passe aucun ordre.</p>
  </div>
`;

type Step = "identifiants" | "attente" | "code" | "reessayer";

/** Errors after which the current form stays usable, without a retry button. */
const INLINE_ERRORS = ["VALIDATION_CODE_INVALID", "TOO_MANY_REQUESTS"];

function errorText(code: string): string {
  switch (code) {
    case "VALIDATION_CODE_INVALID":
      return "Code incorrect.";
    case "TOO_MANY_REQUESTS":
      return "Trop d'essais. Réessaie dans quelques minutes.";
    case "TIMEOUT":
      return "Connexion non confirmée à temps.";
    default:
      return `La connexion a échoué : ${code}`;
  }
}

function normalizePhone(input: string): string {
  const compact = input.replace(/[\s.()-]/g, "");
  if (compact.startsWith("+330")) return "+33" + compact.slice(4);
  if (compact.startsWith("0")) return "+33" + compact.slice(1);
  return compact;
}

function remainingText(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/**
 * The form of the connection of this broker: its steps, its texts and its error codes. It shows
 * only when a step is waiting; the view of the connections decides when it is offered.
 */
export function createTradeRepublicForm(hooks: FormHooks): ConnectionForm {
  const screen = document.createElement("div");
  screen.className = "form-connexion";
  screen.hidden = true;
  screen.innerHTML = MARKUP;

  const find = <T extends HTMLElement>(selector: string) => screen.querySelector<T>(selector)!;
  const errorLine = find<HTMLParagraphElement>(".erreur");
  const remaining = find<HTMLParagraphElement>(".restant");
  const credentials = find<HTMLFormElement>('[data-etape="identifiants"]');
  const codeForm = find<HTMLFormElement>('[data-etape="code"]');
  const retry = find<HTMLButtonElement>('[data-etape="reessayer"]');
  const phone = find<HTMLInputElement>('input[name="phone"]');
  const pin = find<HTMLInputElement>('input[name="pin"]');
  const code = find<HTMLInputElement>('input[name="code"]');

  let status: AuthStatus = { state: "reconnecting" };
  let deadline: number | null = null;
  // True while a login started from this view is running.
  let pending = false;
  // Lets a replaced login finish without touching the view.
  let submission = 0;
  let error: string | null = null;

  function currentStep(): Step | null {
    if (error && !INLINE_ERRORS.includes(error)) return "reessayer";
    switch (status.state) {
      case "needsAuthenticatorCode":
        return "code";
      case "waitingConfirmation":
        return "attente";
      case "loggedOut":
        return "identifiants";
      default:
        return pending ? "identifiants" : null;
    }
  }

  function render(): void {
    const step = currentStep();
    screen.hidden = step === null;
    screen.querySelectorAll<HTMLElement>("[data-etape]").forEach((element) => {
      element.hidden = element.dataset.etape !== step;
    });
    errorLine.hidden = error === null;
    errorLine.textContent = error === null ? "" : errorText(error);
    credentials.querySelector("button")!.disabled = pending;
    showRemaining();
    hooks.onChange();
  }

  function showRemaining(): void {
    remaining.textContent =
      deadline === null ? "" : remainingText(Math.max(0, Math.round((deadline - Date.now()) / 1000)));
  }

  credentials.addEventListener("submit", async (event) => {
    event.preventDefault();
    const secret = pin.value;
    pin.value = "";
    error = null;
    pending = true;
    const current = ++submission;
    render();
    let failure: string | null = null;
    try {
      await authLogin(normalizePhone(phone.value), secret);
    } catch (reason) {
      if (reason !== "CANCELLED") failure = String(reason);
    }
    if (current !== submission) return;
    error = failure;
    pending = false;
    render();
  });

  codeForm.addEventListener("submit", async (event) => {
    event.preventDefault();
    const value = code.value.trim();
    code.value = "";
    error = null;
    render();
    try {
      await authSubmitCode(value);
    } catch (reason) {
      if (reason !== "CANCELLED") error = String(reason);
    }
    render();
  });

  retry.addEventListener("click", () => {
    error = null;
    pending = false;
    submission++;
    // The abandoned login may still be waiting; a new submission cancels it.
    status = { state: "loggedOut" };
    render();
  });

  setInterval(showRemaining, 1000);

  function update(next: AuthStatus): void {
    status = next;
    deadline = next.secondsLeft === undefined ? null : Date.now() + next.secondsLeft * 1000;
    if (next.state === "connected") {
      error = null;
      pending = false;
      phone.value = "+33";
    }
    render();
  }

  // The form follows the session step by step.
  onStatus(update).catch((reason) => console.error(reason));
  authStatus()
    .then(update)
    .catch((reason) => console.error(reason));

  return { element: screen, hasStep: () => !screen.hidden };
}
