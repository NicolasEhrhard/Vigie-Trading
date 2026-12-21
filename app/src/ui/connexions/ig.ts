import { igLogin } from "../../api";
import { secretStore } from "../../platform";
import type { ConnectionForm, FormHooks } from "./formulaires";

const MARKUP = `
  <div class="carte">
    <h2>Connexion à IG</h2>
    <p class="erreur" role="alert"></p>
    <form>
      <label>Clé d'API<input name="apiKey" type="password" autocomplete="off" spellcheck="false" required></label>
      <label>Identifiant<input name="identifier" autocomplete="off" spellcheck="false" required></label>
      <label>Mot de passe<input name="password" type="password" autocomplete="off" required></label>
      <label>Environnement
        <select name="environment">
          <option value="demo">Démo</option>
          <option value="live">Réel</option>
        </select>
      </label>
      <label>Numéro du compte CFD ou spread betting (facultatif)
        <input name="account" autocomplete="off" spellcheck="false" maxlength="20">
      </label>
      <button type="submit" class="principal">Se connecter</button>
      <p class="note">Le numéro ne sert que si IG refuse le compte par défaut de ton identifiant (un compte d'actions) : il se lit dans Mon IG, sous tes comptes.</p>
      <p class="note">La clé se crée dans les réglages de ton compte IG. Vigie ne fait que lire : elle ne passe jamais d'ordre.</p>
      <p class="note">Ta clé, ton identifiant et ton mot de passe sont enregistrés dans ${secretStore}, jamais ailleurs.</p>
    </form>
  </div>
`;

/**
 * The form of the connection of IG: the key of its API, the identifier, the password and the
 * environment. It shows when the person asks for it, and closes once IG accepted them. What is
 * typed leaves the fields as soon as it is sent: nothing of it is kept here.
 */
export function createIgForm(hooks: FormHooks): ConnectionForm {
  const screen = document.createElement("div");
  screen.className = "form-connexion";
  screen.hidden = true;
  screen.innerHTML = MARKUP;

  const form = screen.querySelector<HTMLFormElement>("form")!;
  const errorLine = screen.querySelector<HTMLParagraphElement>(".erreur")!;
  const submit = form.querySelector<HTMLButtonElement>("button")!;
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement | HTMLSelectElement;

  let pending = false;
  let error: string | null = null;

  function render(): void {
    errorLine.hidden = error === null;
    errorLine.textContent = error ?? "";
    submit.disabled = pending;
    submit.textContent = pending ? "Connexion…" : "Se connecter";
    hooks.onChange();
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const apiKey = field("apiKey").value;
    const identifier = field("identifier").value;
    const password = field("password").value;
    const environment = field("environment").value === "live" ? "live" : "demo";
    const account = field("account").value;
    // Nothing typed stays in the page while IG answers.
    field("apiKey").value = "";
    field("password").value = "";
    error = null;
    pending = true;
    render();
    try {
      await igLogin(apiKey, identifier, password, environment, account);
      field("identifier").value = "";
      field("account").value = "";
      screen.hidden = true;
    } catch (reason) {
      error = String(reason);
    }
    pending = false;
    render();
  });

  return {
    element: screen,
    hasStep: () => !screen.hidden,
    show(): void {
      screen.hidden = false;
      error = null;
      render();
    },
  };
}
