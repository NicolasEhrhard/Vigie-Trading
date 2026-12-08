# Vigie sur Mac

Préparé le 2026-12-01 depuis un PC Windows : **le code n'a jamais été compilé ni lancé sur
Mac.** Tout ce qui suit est à vérifier sur un vrai Mac.

## Ce qui a été fait

| Sujet | Changement |
|---|---|
| Codes enregistrés | `Cargo.toml` active le trousseau de macOS (`apple-native`) en plus du coffre de Windows. Sans cela, le téléphone, le PIN et la clé API n'auraient pas été retenus. |
| Claude Code | `ai/claude_code.rs` cherche `claude` dans `~/.local/bin`, puis `/opt/homebrew/bin` et `/usr/local/bin` (Homebrew), puis dans le PATH. Une application lancée depuis le Finder n'a pas le PATH du terminal. |
| Raccourcis | `Cmd` remplace `Ctrl` (recherche, panneau Claude, vues 1 à 3, « suivre » dans la recherche). Les étiquettes affichent « ⌘ ». |
| Textes | « trousseau de macOS » à la place de « coffre sécurisé de Windows », commandes du Terminal, « version du système ». |
| Commande de connexion | Les réglages montrent la commande avec le **chemin complet** du programme, car son dossier n'est pas toujours dans le PATH (le cas sur ton PC). |
| Paquet | `tauri.conf.json` : macOS 13 minimum (le CSS utilise `:has` et `color-mix`), catégorie « Finance ». |
| Construction | `.github/workflows/mac.yml` : construit un `.dmg` pour Mac Apple Silicon (M1 et suivants ; pas de version Intel) sur un Mac de GitHub, à lancer à la main. |
| Publication | Depuis la 0.3.1, `publier.yml` construit aussi le Mac après Windows et le dépose dans la même « Release » : `.dmg` à installer, `.app.tar.gz` et `.sig` pour les mises à jour, entrée `darwin-aarch64` dans `latest.json`. |

## Donner Vigie à quelqu'un sur Mac

1. Télécharger le `.dmg` de la dernière « Release » du dépôt et le lui envoyer (ou lui donner le lien).
2. Il glisse Vigie dans Applications, puis l'ouvre une première fois comme indiqué dans « Lancer une application non signée » plus bas.
3. Ensuite, Vigie se met à jour seule, comme sous Windows. Seul le premier lancement demande cette manipulation.

## Ce qui reste inconnu

- La compilation sur macOS (le trousseau, le chemin des programmes, les dépendances C).
- L'affichage dans le moteur web de macOS : graphiques, calendrier, fenêtre de 1600 px sur un portable.
- Le trousseau : les codes tiennent dans une seule entrée (`mon-suivi` / `secrets`). Au premier lancement après le regroupement (0.4.2), chaque ancienne entrée est demandée pour la lecture puis pour l'effacement : une quinzaine de demandes, une seule fois. Répondre **« Toujours autoriser »** : « Autoriser » ne vaut que pour une lecture. Depuis la signature maison (voir plus bas), « Toujours autoriser » devrait tenir après les mises à jour ; une dernière demande est attendue à la première version signée. Pas encore vérifié sur un Mac.
- Le dossier d'export `Documents/Mon suivi` : macOS peut demander l'accès à Documents.
- Trade Republic : l'application se présente toujours comme un navigateur Windows (`tr/device.rs`, `tr/mod.rs`). Cela ne devrait pas gêner, mais rien ne le garantit.
- Le workflow GitHub n'a jamais tourné.

## Construire

Sans Mac : sur GitHub, onglet « Actions », « Construire pour Mac », « Run workflow ». Le `.dmg`
est dans les « Artifacts » de l'exécution. Il faut que le dépôt soit sur GitHub avec la branche
qui contient le fichier.

Avec un Mac, depuis le dossier `app` (Xcode Command Line Tools, Rust et Node 22 installés) :

```bash
rustup target add aarch64-apple-darwin
npm ci
npm run tauri build -- --target aarch64-apple-darwin
```

Le `.dmg` est dans `src-tauri/target/aarch64-apple-darwin/release/bundle/dmg`.

## Signature maison

macOS laisse Vigie lire le trousseau selon sa signature. Sans certificat, la signature change à
chaque version, et le mot de passe du trousseau est redemandé après chaque mise à jour. Vigie est
donc signée avec un certificat fait maison, « Vigie Signature », toujours le même (valable
jusqu'en 2046). Il ne remplace pas la signature d'Apple : le premier lancement reste bloqué
(voir ci-dessous).

- Script : `.github/scripts/certificat-mac.sh`, appelé par `publier.yml` et `mac.yml`.
- Secrets du dépôt : `MAC_CERTIFICAT` (le `.p12` en base64) et `MAC_CERTIFICAT_MOT_DE_PASSE`.
  Sans eux, la construction Mac s'arrête plutôt que de publier une Vigie non signée.
- Originaux, hors du dépôt : `Documents/Vigie-signature-mac` sur le PC. **Ne pas les perdre ni
  en refaire** : un nouveau certificat ferait redemander le trousseau à tous les Mac.

## Lancer une application non signée

Sans signature d'Apple (compte développeur payant), macOS bloque le premier lancement. À
essayer, dans l'ordre : clic droit sur l'application, « Ouvrir » ; puis « Réglages Système »,
« Confidentialité et sécurité », « Ouvrir quand même » ; en dernier recours dans le Terminal :

```bash
xattr -dr com.apple.quarantine /Applications/Vigie.app
```

## Données

Base et journaux : `~/Library/Application Support/mon-suivi`. Codes : trousseau de session
(« Trousseau d’accès »), une seule entrée pour tous (`src-tauri/src/secrets/bundle.rs`).

## Claude Code sur Mac

Installation : `curl -fsSL https://claude.ai/install.sh | bash` (ou `brew install --cask
claude-code`). macOS 13 minimum. Connexion : `claude auth login`.
