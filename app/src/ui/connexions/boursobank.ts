import { bankAccounts, bankCancel, bankChoose, bankConfirm, bankKnown, bankLogin, type BankChoice, type BankStep, type BankStop } from "../../api";
import { estDiscret, MASQUE, montant } from "../../format";
import { connectionsNow } from "../../marche";
import { secretStore } from "../../platform";
import { button, node } from "../courtiers/commun";
import { alertLine, reasonOf } from "./fichier";
import type { ConnectionForm, FormHooks } from "./formulaires";

const CONNECTION = "bourso";

type Shown =
  | { step: "type" }
  | { step: "phone"; until: number }
  | { step: "choose"; accounts: BankChoice[] }
  | { step: "stop"; title: string; text: string; retry: boolean }
  | { step: "wait"; text: string };

const isStop = (reason: unknown): reason is BankStop =>
  typeof reason === "object" && reason !== null && "kind" in reason && "text" in reason;

function remaining(until: number): string {
  const seconds = Math.max(0, Math.round((until - Date.now()) / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/**
 * The form of BoursoBank (PLAN-19, lot 178): the client number and the password, the confirmation
 * on the phone, then the accounts to follow. The password leaves the field as soon as it is sent,
 * and is never sent again without a click. Closing the form leaves the login.
 */
export function createBoursoBankForm(hooks: FormHooks): ConnectionForm {
  const element = node("div", "form-connexion");
  const box = node("div", "carte");
  element.append(box);
  let shown: Shown = { step: "type" };
  let error = "";
  let busy = false;
  /** « ••••5678 », once a number is kept: only the password is asked then. */
  let known: string | undefined;
  let typed = "";
  let ticked = new Set<string>();
  /** Raised when the form is opened or left: a late answer for before is dropped. */
  let turn = 0;

  const isSetUp = () => connectionsNow()?.connections.find((card) => card.id === CONNECTION);
  const isOpen = () => isSetUp()?.status === "UP_TO_DATE" || isSetUp()?.status === "FAILING";

  function go(next: Shown): void {
    shown = next;
    busy = false;
    render();
  }

  function stopped(reason: unknown): void {
    if (!isStop(reason)) {
      go({ step: "stop", title: "Vigie n'a pas pu finir la connexion.", text: reasonOf(reason), retry: true });
    } else if (reason.kind === "INPUT") {
      error = reason.text;
      // A refused password goes back to the form; a wrong choice stays on the accounts.
      go(shown.step === "choose" ? shown : { step: "type" });
    } else if (reason.kind === "STOP") {
      go({ step: "stop", title: reason.title, text: reason.text, retry: reason.retry });
    } else {
      go({ step: "type" });
    }
  }

  /** Runs what the core does, unless the form was left meanwhile. */
  async function follow(work: () => Promise<BankStep>): Promise<void> {
    const mine = turn;
    try {
      const step = await work();
      if (mine !== turn) return;
      if (step.step === "phone") {
        go({ step: "phone", until: Date.now() + step.secondsLeft * 1000 });
        void follow(bankConfirm);
      } else if (step.step === "choose") {
        choose(step.accounts);
      } else {
        done();
      }
    } catch (reason) {
      if (mine === turn) stopped(reason);
    }
  }

  function choose(accounts: BankChoice[]): void {
    ticked = new Set(accounts.filter((account) => account.followed).map((account) => account.id));
    go({ step: "choose", accounts });
  }

  function done(): void {
    turn += 1;
    typed = "";
    error = "";
    shown = { step: "type" };
    busy = false;
    element.hidden = true;
    hooks.onDone?.(CONNECTION);
  }

  // ---- The steps ----

  function field(label: string, input: HTMLInputElement): HTMLElement {
    const line = node("label", "", label);
    input.autocomplete = "off";
    input.inputMode = "numeric";
    line.append(input);
    return line;
  }

  function typeStep(): HTMLElement {
    const form = node("form");
    form.dataset.etape = "identifiants";
    const number = node("input");
    number.name = "number";
    number.required = true;
    number.disabled = busy;
    if (known) {
      number.value = known;
      number.readOnly = true;
    } else {
      number.value = typed;
      number.placeholder = "8 chiffres";
    }
    const password = node("input");
    password.type = "password";
    password.name = "password";
    password.required = true;
    password.disabled = busy;
    const send = button(busy ? "Connexion…" : "Se connecter", "principal");
    send.type = "submit";
    send.disabled = busy;
    form.append(
      ...(error ? [alertLine(error)] : []),
      field("Numéro client", number),
      field("Mot de passe", password),
      send,
      node("p", "note", `Ton mot de passe part seulement chez BoursoBank. Vigie ne le garde pas ; ton numéro client et ta session sont dans ${secretStore}.`),
      node("p", "note", "Accès non officiel : il peut cesser de fonctionner à tout moment. Vigie ne fait que lire, jamais de virement."),
    );
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      if (busy) return;
      const secret = password.value;
      password.value = "";
      if (!known) typed = number.value.trim();
      error = "";
      busy = true;
      render();
      void follow(() => bankLogin(known ? null : typed, secret));
    });
    return form;
  }

  function phoneStep(until: number): HTMLElement {
    const step = node("div");
    step.dataset.etape = "attente";
    const left = node("p", "restant num", remaining(until));
    const actions = node("div", "actions-dialogue");
    actions.append(button("Annuler", "lien", () => leave({ step: "type" })));
    step.append(node("p", "", "Confirme la connexion dans l'application BoursoBank sur ton téléphone."), left, actions);
    return step;
  }

  function chooseStep(accounts: BankChoice[]): HTMLElement {
    const step = node("div");
    step.dataset.etape = "comptes";
    const save = button(busy ? "Enregistrement…" : "Suivre ces comptes", "principal", () => void keep());
    const allow = () => (save.disabled = busy || ticked.size === 0);
    const list = node("div", "comptes-banque");
    for (const account of accounts) {
      const line = node("label");
      const box = node("input");
      box.type = "checkbox";
      box.checked = ticked.has(account.id);
      box.disabled = busy;
      box.addEventListener("change", () => {
        if (box.checked) ticked.add(account.id);
        else ticked.delete(account.id);
        allow();
      });
      const words = node("span", "", account.name);
      if (account.name !== account.kind) words.append(node("small", "", account.kind));
      const balance = account.balance === undefined ? "—" : estDiscret() ? `${MASQUE} €` : montant(account.balance);
      line.append(box, words, node("span", "num", balance));
      list.append(line);
    }
    allow();
    step.append(
      node("p", "", "Quels comptes veux-tu suivre ?"),
      ...(error ? [alertLine(error)] : []),
      list,
      save,
      node("p", "note", "Un compte décoché n'est jamais ouvert par Vigie."),
    );
    return step;
  }

  async function keep(): Promise<void> {
    const mine = turn;
    busy = true;
    error = "";
    render();
    try {
      await bankChoose([...ticked]);
      if (mine === turn) done();
    } catch (reason) {
      if (mine === turn) stopped(reason);
    }
  }

  function stopStep(title: string, text: string, retry: boolean): HTMLElement {
    const step = node("div");
    step.dataset.etape = "arret";
    step.append(alertLine(title), node("p", "", text));
    if (retry) step.append(button("Réessayer", "principal", () => go({ step: "type" })));
    return step;
  }

  function render(): void {
    const step =
      shown.step === "type"
        ? typeStep()
        : shown.step === "phone"
          ? phoneStep(shown.until)
          : shown.step === "choose"
            ? chooseStep(shown.accounts)
            : shown.step === "stop"
              ? stopStep(shown.title, shown.text, shown.retry)
              : node("p", "", shown.text);
    box.replaceChildren(step);
    if (shown.step === "type" && !busy) {
      step.querySelector<HTMLInputElement>("input:not([readonly])")?.focus();
    }
    hooks.onChange();
  }

  /** Leaves the login in progress: what it still answers is dropped. */
  function leave(next: Shown): void {
    turn += 1;
    bankCancel().catch((reason) => console.error(reason));
    error = "";
    go(next);
  }

  setInterval(() => {
    const left = box.querySelector(".restant");
    if (left && shown.step === "phone") left.textContent = remaining(shown.until);
  }, 1000);

  element.hidden = true;
  return {
    element,
    title: (update) => (isOpen() ? "Comptes BoursoBank" : update ? "Se reconnecter à BoursoBank" : "Connexion à BoursoBank"),
    hasStep: () => !element.hidden,
    show(): void {
      turn += 1;
      const mine = turn;
      element.hidden = false;
      error = "";
      typed = "";
      if (isOpen()) {
        // The session is open: only the choice of the accounts can change.
        go({ step: "wait", text: "Lecture de tes comptes…" });
        bankAccounts()
          .then((accounts) => mine === turn && choose(accounts))
          .catch((reason) => mine === turn && stopped(reason));
        return;
      }
      known = undefined;
      go({ step: "type" });
      bankKnown()
        .then((now) => {
          if (mine !== turn || busy || now.number === undefined) return;
          known = now.number;
          render();
        })
        .catch((reason) => console.error(reason));
    },
    close(): void {
      if (element.hidden) return;
      element.hidden = true;
      leave({ step: "type" });
    },
  };
}
