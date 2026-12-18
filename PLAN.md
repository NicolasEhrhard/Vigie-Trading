# Plan de construction — « Mon suivi »

Application de bureau Windows de suivi et d'analyse d'un compte Trade Republic (PEA, CTO, crypto).
Elle ne passe **jamais** d'ordre de bourse.

Plan rédigé le 2026-11-26. Maquette de référence : `maquettes/ac-poste-et-focus.html`.

---

## 0. Règles pour l'exécutant — à lire avant tout

1. **Suivre les lots dans l'ordre**, un par un, sans en sauter, sans en fusionner, sans en commencer un avant que le précédent soit terminé et validé.
2. **Ne rien ajouter** qui n'est pas écrit ici : pas de fonctionnalité, pas de bibliothèque, pas de fichier, pas de paramètre, pas de réorganisation du code « pour faire mieux ».
3. **Ne rien changer** à ce qui est écrit : noms de fichiers, noms de fonctions, noms de tables, versions, textes affichés, couleurs. Les noms sont imposés.
4. **En cas d'impossibilité** (erreur de compilation sur une fonction décrite ici, réponse inattendue d'un serveur, bibliothèque introuvable) :
   - appliquer la consigne « Si ça échoue » du paragraphe concerné quand elle existe ;
   - sinon **ne pas inventer** : écrire le problème dans `app/docs/blocages.md` (date, lot, étape, commande lancée, message d'erreur exact) puis **s'arrêter et demander à l'utilisateur**.
5. **Points ⛔ ARRÊT** : s'arrêter, montrer ce qui est demandé à l'utilisateur, attendre qu'il écrive « continue ».
6. **Fin de chaque lot** : vérifier un par un les critères « Terminé quand », lancer les commandes de vérification, puis `git add -A` et `git commit -m "Lot N : <titre du lot>"`. Jamais de `git push`.
7. **Langues** : code, noms, commentaires et messages de journal en **anglais**. Tout texte affiché à l'écran en **français**, exactement comme écrit dans ce plan.
8. **Secrets** : le numéro de téléphone, le code PIN et les cookies de session ne sont **jamais** écrits dans un fichier en clair, un journal, un message d'erreur, une sortie de console ou un commit.
9. **Ne jamais modifier** le dossier `maquettes/`, ni ce fichier `PLAN.md`.
10. **La maquette sert de référence visuelle** : disposition, couleurs, tailles, libellés. Quand ce plan et la maquette diffèrent, **le plan l'emporte**.
11. Commentaires de code : uniquement pour expliquer un *pourquoi* non évident. Pas de code commenté, pas de `TODO`.

---

## 1. Décisions déjà prises (ne pas les rediscuter)

| Sujet | Décision |
|---|---|
| Plateforme | Windows 11 uniquement, sur PC |
| Technologie | Tauri 2 ; cœur en Rust ; écran en TypeScript sans cadre applicatif (pas de React, Vue, Svelte) |
| Graphiques de cours | Bibliothèque `lightweight-charts` 5.3 |
| Stockage local | SQLite (fichier unique) |
| Connexion Trade Republic | Accès non officiel, connexion web « v2 » (validation par notification sur le téléphone) |
| Identifiants | Téléphone et code PIN dans le Gestionnaire d'identification Windows ; reconnexion automatique |
| Titres proposés | Uniquement ceux que la recherche Trade Republic renvoie |
| Cours des graphiques | Bourse principale du titre (Yahoo Finance) ; crypto sur Binance (paire en euros) |
| Calcul des gains | Prix réels Trade Republic (opérations et cours Trade Republic), jamais les cours de la bourse principale |
| Écran | Maquette A + C : poste de travail, et touche F pour le plein écran du graphique |
| Ordres de bourse | Aucun. Aucune fonction d'achat, de vente, de plan d'épargne ou de virement ne doit exister dans le code |
| Changement côté Trade Republic | Toute demande qui n'aboutit plus doit être signalée clairement à l'écran (voir § 7.6) |

---

## 2. Arborescence finale

```
C:\Perso\TradeApp\
├─ PLAN.md                     (ce fichier, ne pas modifier)
├─ maquettes\                  (ne pas modifier)
├─ ref\pytr\                   (copie de lecture de pytr, lot 0, jamais compilée ni modifiée)
└─ app\
   ├─ package.json
   ├─ tsconfig.json
   ├─ vite.config.ts
   ├─ index.html
   ├─ docs\
   │  ├─ blocages.md
   │  ├─ tr-samples\           (réponses Trade Republic anonymisées, lot 4)
   │  └─ tr-correspondances.md (lot 4)
   ├─ src\                     (écran, TypeScript)
   │  ├─ main.ts
   │  ├─ api.ts                (appels au cœur Rust, types partagés)
   │  ├─ format.ts             (formatage des nombres, dates, signes)
   │  ├─ state.ts              (état de l'écran)
   │  ├─ styles\
   │  │  ├─ theme.css
   │  │  └─ app.css
   │  └─ ui\
   │     ├─ topbar.ts
   │     ├─ watchlist.ts
   │     ├─ ribbon.ts
   │     ├─ chartView.ts
   │     ├─ indicatorMenu.ts
   │     ├─ gainsPanel.ts
   │     ├─ focusPanel.ts
   │     ├─ palette.ts
   │     ├─ statusPanel.ts
   │     └─ loginView.ts
   └─ src-tauri\
      ├─ Cargo.toml
      ├─ build.rs
      ├─ tauri.conf.json
      ├─ capabilities\default.json
      ├─ icons\                (générées par Tauri)
      └─ src\
         ├─ main.rs
         ├─ lib.rs
         ├─ error.rs
         ├─ state.rs
         ├─ commands.rs
         ├─ events.rs
         ├─ secrets.rs
         ├─ sync.rs
         ├─ alerts.rs
         ├─ db\
         │  ├─ mod.rs
         │  ├─ schema.sql
         │  └─ repo.rs
         ├─ tr\
         │  ├─ mod.rs
         │  ├─ auth.rs
         │  ├─ device.rs
         │  ├─ ws.rs
         │  ├─ delta.rs
         │  ├─ topics.rs
         │  ├─ models.rs
         │  └─ export.rs
         ├─ market\
         │  ├─ mod.rs
         │  ├─ openfigi.rs
         │  ├─ yahoo.rs
         │  ├─ binance.rs
         │  ├─ resolver.rs
         │  └─ candles.rs
         ├─ domain\
         │  ├─ mod.rs
         │  ├─ indicators.rs
         │  ├─ positions.rs
         │  ├─ perf.rs
         │  └─ classify.rs
         └─ bin\
            └─ tr_discovery.rs
```

---

## 3. Outils et versions imposés

### 3.1 Outils sur le PC
- Rust stable (via `rustup`), cible `x86_64-pc-windows-msvc`.
- « Microsoft C++ Build Tools » avec la charge « Développement Desktop en C++ ».
- Node.js ≥ 20 (déjà présent : v24).
- WebView2 (déjà présent sur Windows 11).

### 3.2 Paquets npm (versions exactes)
| Paquet | Version |
|---|---|
| `@tauri-apps/cli` (dev) | 2.12.6 |
| `@tauri-apps/api` | 2.12.5 |
| `@tauri-apps/plugin-notification` | 2.8.1 |
| `lightweight-charts` | 5.3.0 |
| `@fontsource/barlow` | 5.3.0 |
| `@fontsource/barlow-semi-condensed` | 5.3.0 |
| `vite` (dev) | 8.3.8 |
| `typescript` (dev) | 7.0.2 |

Rien d'autre côté npm.

### 3.3 Dépendances Rust (`app/src-tauri/Cargo.toml`)
```toml
[package]
name = "mon-suivi"
version = "0.1.0"
edition = "2021"
default-run = "mon-suivi"

[lib]
name = "mon_suivi_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[[bin]]
name = "tr_discovery"
path = "src/bin/tr_discovery.rs"

[build-dependencies]
tauri-build = { version = "2.7", features = [] }

[dependencies]
tauri = { version = "2.12", features = [] }
tauri-plugin-notification = "2.8"
tokio = { version = "1.54", features = ["full"] }
tokio-tungstenite = { version = "0.30", features = ["rustls-tls-native-roots"] }
futures-util = "0.3"
rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12", "logging"] }
reqwest = { version = "0.13", default-features = false, features = ["rustls-no-provider", "json", "cookies", "http2", "charset", "system-proxy"] }
reqwest_cookie_store = { version = "0.10", features = ["serde"] }
cookie_store = "0.22"
rusqlite = { version = "0.43", features = ["bundled"] }
keyring = { version = "3.6", features = ["windows-native"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
tracing-appender = "0.2"
chrono = { version = "0.4", features = ["serde"] }
chrono-tz = "0.10"
csv = "1.4"
sha2 = "0.11"
base64 = "0.23"
urlencoding = "2.1"
gethostname = "1.1"

[profile.release]
lto = true
codegen-units = 1
opt-level = 3
strip = true
panic = "abort"
```
Rien d'autre côté Rust.

**Fournisseur de chiffrement réseau** : tout premier appel de `run()` dans `lib.rs`, avant tout accès réseau :
```rust
let _ = rustls::crypto::ring::default_provider().install_default();
```

**Si ça échoue** (une version ou une option de bibliothèque est refusée par `cargo`) : prendre la version la plus récente du même numéro majeur proposée par `cargo`, la noter dans `app/docs/blocages.md`, continuer. Si c'est un nom d'option qui n'existe pas : ⛔ ARRÊT.

---

## 4. Contrats avec les services extérieurs

### 4.1 Trade Republic — accès non officiel

**Référence de lecture** : `ref/pytr/pytr/api.py` (licence MIT). Quand un détail manque ci-dessous, le lire dans ce fichier et le reproduire à l'identique. Ne jamais exécuter pytr.

#### 4.1.1 Constantes (`tr/mod.rs`)
```rust
pub const HOST: &str = "https://api.traderepublic.com";
pub const WS_URL: &str = "wss://api.traderepublic.com";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";
pub const APP_VERSION: &str = "2.2631.13";
pub const WEB_PLATFORM: &str = "web-pro";
pub const SESSION_REFRESH_SECS: u64 = 290;
pub const WS_PROTOCOL_MAIN: u32 = 31;
pub const WS_PROTOCOL_HISTORY: u32 = 34;
```
`APP_VERSION`, `WEB_PLATFORM` et `USER_AGENT` peuvent être remplacés par les réglages `tr.app_version`, `tr.platform`, `tr.user_agent` de la table `settings` s'ils existent (pour réparer sans recompiler).

#### 4.1.2 En-têtes de connexion (`tr/device.rs`)
Envoyés **uniquement** sur les appels de connexion et de session :
- `User-Agent: <USER_AGENT>`
- `X-TR-Device-Info: <base64 du JSON appareil>`
- `X-TR-App-Version: <APP_VERSION>`
- `X-Tr-Platform: <WEB_PLATFORM>`
- `Accept-Language: fr`

JSON appareil (clés et valeurs exactes) :
```json
{ "stableDeviceId": "<sha512 hex>", "browser": "Chrome", "browserVersion": "146.0.0.0",
  "os": "Windows", "osVersion": "10", "timezone": "Europe/Paris", "timezoneOffset": <minutes>,
  "screen": "1920x1080x24", "preferredLanguages": ["fr-FR", "fr"], "numberOfCores": <nb cœurs> }
```
- `stableDeviceId` = SHA-512 en hexadécimal minuscule de `"<nom du PC>|mon-suivi|x86_64|Windows"` (nom du PC via `gethostname`).
- `timezoneOffset` = opposé du décalage en minutes de l'heure de Paris par rapport à l'heure universelle, au moment de l'appel (−60 en hiver, −120 en été), comme en JavaScript.
- `numberOfCores` = `std::thread::available_parallelism()`.

#### 4.1.3 Connexion v2 (`tr/auth.rs`)
1. `POST {HOST}/api/v2/auth/web/login`, corps JSON `{"phoneNumber": "<+33…>", "pin": "<PIN>"}`. Lire `processId`.
2. `GET {HOST}/api/v2/auth/web/login/processes/{processId}` : lire `requiredAction`, `status`, `expiresAt`.
   - Si `requiredAction == "AUTHENTICATOR_VERIFICATION"` : demander le code à l'écran (§ 7.7), puis `POST {HOST}/api/v2/auth/web/login/processes/{processId}/authenticator-verification` avec `{"code": "<code>"}`.
3. Interroger le même `GET` **toutes les 2 secondes** jusqu'à `status` = `CONFIRMED` ou `COMPLETED` → connecté. Tout autre statut que `PENDING` = échec. Délai limite = `expiresAt` (millisecondes si > 1e11, sinon secondes ; ou date ISO) ; à défaut 120 secondes.
4. Erreurs : lire `errors[0].errorCode` dans le corps de réponse (`PROCESS_GONE`, `ALREADY_PROCESSED`, `NOT_FOUND`, `TOO_MANY_REQUESTS`, `VALIDATION_CODE_INVALID`, `VALIDATION_CODE_ALREADY_USED`).
5. Les cookies reçus sont gardés dans un `reqwest_cookie_store::CookieStoreMutex` partagé, puis enregistrés (§ 4.1.7).

#### 4.1.4 Maintien de la session
- Avant chaque appel web, si la dernière actualisation date de plus de `SESSION_REFRESH_SECS` : `GET {HOST}/api/v1/auth/web/session`, puis enregistrer les cookies.
- Une tâche de fond fait aussi cette actualisation toutes les 290 secondes tant que l'application est ouverte.
- **Reprise au démarrage** : charger les cookies enregistrés, appeler `GET {HOST}/api/v2/auth/account`. Succès = connecté (lire `securitiesAccountNumber`). Échec = effacer les cookies et lancer la connexion v2 avec les identifiants enregistrés.

#### 4.1.5 Canal temps réel (`tr/ws.rs`, `tr/delta.rs`)
- Ouverture : `WS_URL`, en-têtes `User-Agent` et `Cookie: nom=valeur; nom=valeur` (cookies dont le domaine finit par `traderepublic.com`).
- Premier message envoyé : `connect <protocole> <JSON>` avec le JSON
  `{"locale":"fr","platformId":"webtrading","platformVersion":"chrome - 146.0.0","clientId":"app.traderepublic.com","clientVersion":"5582"}`.
- La première réponse doit être exactement `connected`, sinon échec.
- Abonnement : `sub <id> <JSON>` ; désabonnement : `unsub <id>`. Les `id` sont des entiers croissants à partir de 1, propres à chaque connexion.
- Réponse : `<id> <code> <contenu>`. Code `A` = réponse complète ; `D` = différence à appliquer à la réponse précédente du même `id` ; `C` = abonnement terminé ; `E` = erreur (désabonner et remonter l'erreur avec son contenu brut).
- **Application d'une différence** (`delta.rs`) : découper le contenu sur `\t`. Pour chaque morceau :
  - commence par `=` + nombre n : recopier n caractères de la réponse précédente à partir de la position courante, avancer de n ;
  - commence par `-` + nombre n : avancer de n sans recopier ;
  - commence par `+` : prendre **tout le morceau** (avec son `+`), remplacer chaque `+` par une espace, décoder les `%XX`, enlever les espaces au début et à la fin, ajouter le résultat.
  - Les positions comptent des **caractères Unicode**, pas des octets.
- Deux connexions : **principale** (protocole 31, toujours ouverte) ; **historique** (protocole 34, ouverte à la demande, fermée après 60 secondes sans demande) — uniquement pour `aggregateHistoryLight`.
- Reconnexion automatique de la connexion principale après coupure : attentes successives 1, 2, 5, 10, 30 secondes, puis 30 secondes en boucle. Après reconnexion, refaire tous les abonnements actifs.

#### 4.1.6 Demandes utilisées (`tr/topics.rs`) — et **seulement** celles-ci
| Usage | Message `sub` |
|---|---|
| Comptes du client | `{"type":"accountPairs"}` |
| Positions d'un compte | `{"type":"compactPortfolioByType","secAccNo":"<n°>"}` |
| Fiche d'un titre | `{"type":"instrument","id":"<ISIN>"}` |
| Éligibilité / adéquation | `{"type":"instrumentSuitability","instrumentId":"<ISIN>"}` (forme exacte : voir `ref/pytr`) |
| Cours en direct | `{"type":"ticker","id":"<ISIN>.<place>"}` |
| Recherche | `{"type":"neonSearch","data":{"q":"<texte>","page":1,"pageSize":20,"filter":[]}}` (forme exacte : voir `ref/pytr`, méthode `search`) |
| Étiquettes de recherche | `{"type":"neonSearchTags"}` |
| Liste à surveiller | `{"type":"watchlist"}` ; ajout `{"type":"addToWatchlist","instrumentId":"<ISIN>"}` ; retrait `{"type":"removeFromWatchlist","instrumentId":"<ISIN>"}` (formes exactes : voir `ref/pytr`) |
| Historique de cours Trade Republic | `{"type":"aggregateHistoryLight","range":"1y","id":"<ISIN>.<place>"}` sur la connexion **historique** |
| Opérations (secours) | `{"type":"timelineTransactions"}` et `{"type":"timelineDetailV2","id":"<id>"}` (formes exactes : voir `ref/pytr`) |

Appels web (cookies de session, sans les en-têtes de connexion) :
| Usage | Appel |
|---|---|
| Compte principal | `GET {HOST}/api/v2/auth/account` |
| Comptes liés | `GET {HOST}/api/v1/customer/relationships/detailed` |
| Export officiel des opérations | `POST {HOST}/api/v1/portfolio-analytics/transactions/export/request` → `jobId` ; `GET …/export/status?jobId=<id>` toutes les 2 s jusqu'à `COMPLETED` ; `GET …/export/download?jobId=<id>` → fichier CSV |

Le corps exact de la demande d'export n'est pas documenté : il est établi au lot 4 (§ Lot 4, étape 6).

#### 4.1.7 Enregistrement des secrets (`secrets.rs`)
Gestionnaire d'identification Windows via `keyring::Entry::new("mon-suivi", <nom>)` :
- `tr.phone` — numéro au format international (`+33…`) ;
- `tr.pin` — code PIN ;
- `tr.cookies.count` puis `tr.cookies.0`, `tr.cookies.1`, … — cookies sérialisés en JSON par `reqwest_cookie_store`, découpés en morceaux de **1000 caractères** (limite de taille d'une entrée Windows).

Fonctions : `save_credentials`, `load_credentials`, `save_cookies`, `load_cookies`, `clear_all`. Rien d'autre n'est stocké hors de SQLite.

### 4.2 OpenFIGI — trouver les bourses d'un titre (`market/openfigi.rs`)
- `POST https://api.openfigi.com/v3/mapping`, en-tête `Content-Type: application/json`, corps : tableau de **10 demandes au plus** `{"idType":"ID_ISIN","idValue":"<ISIN>"}`.
- Pas de clé. Limite : **25 appels par minute**. Si réponse 429 : attendre le nombre de secondes de l'en-tête `retry-after`.
- Chaque élément de réponse : `data` (liste) ou `warning` / `error`. Lire `ticker`, `exchCode`, `name`, `securityType`.
- Résultat mis en cache dans `chart_sources` : ne jamais redemander un ISIN déjà résolu, sauf demande explicite (bouton « Rechercher à nouveau les bourses », § 7.3).

### 4.3 Yahoo Finance — cours des bourses (`market/yahoo.rs`)
- `GET https://query1.finance.yahoo.com/v8/finance/chart/<symbole>?period1=<début unix>&period2=<fin unix>&interval=<unité>`, en-tête `User-Agent: <USER_AGENT>`.
- **Toujours** `period1`/`period2`, **jamais** `range=max` (qui renvoie des bougies mensuelles).
- Réponse : `chart.result[0]` → `timestamp[]`, `indicators.quote[0].open/high/low/close/volume[]`, `meta.currency`, `meta.exchangeName`. Ignorer les points dont `close` est nul. `chart.error` non nul = erreur à remonter.
- Profondeur disponible (vérifiée le 2026-11-26) :

| Unité | Valeur `interval` | Profondeur | Découpage des demandes |
|---|---|---|---|
| 1 min | `1m` | 30 jours | tranches de 7 jours |
| 5 min | `5m` | 60 jours | une demande |
| 15 min | `15m` | 60 jours | une demande |
| 1 heure | `1h` | 730 jours | une demande |
| Jour | `1d` | tout (`period1=0`) | une demande |

- La semaine n'est **pas** demandée : elle est calculée à partir des bougies journalières (§ 6.5).
- Pause d'au moins 300 ms entre deux appels Yahoo.

### 4.4 Binance — cours des crypto-monnaies (`market/binance.rs`)
- `GET https://data-api.binance.vision/api/v3/klines?symbol=<PAIRE>&interval=<unité>&startTime=<ms>&limit=1000`.
- Unités : `1m`, `5m`, `15m`, `1h`, `1d`. Réponse : tableau de 12 valeurs par bougie : [0] heure d'ouverture (ms), [1] ouverture, [2] haut, [3] bas, [4] clôture, [5] volume (textes à convertir en nombres).
- Pour remonter l'historique : avancer `startTime` à la dernière heure reçue + 1 ms jusqu'à recevoir moins de 1000 bougies.
- Profondeur gardée : `1m` 30 jours, `5m` et `15m` 60 jours, `1h` 730 jours, `1d` tout.

### 4.5 Correspondance bourse → symbole Yahoo (`market/resolver.rs`)
| `exchCode` OpenFIGI | Bourse (libellé affiché) | Suffixe Yahoo |
|---|---|---|
| FP | Euronext Paris | `.PA` |
| GY | Xetra | `.DE` |
| NA | Euronext Amsterdam | `.AS` |
| BB | Euronext Bruxelles | `.BR` |
| IM | Borsa Italiana | `.MI` |
| SM | Bourse de Madrid | `.MC` |
| SW | SIX Swiss Exchange | `.SW` |
| LN | Bourse de Londres | `.L` |
| US | Bourses américaines | *(aucun)* |

- Symbole Yahoo = `ticker` OpenFIGI, où `/` et les espaces sont remplacés par `-`, suivi du suffixe.
- Seuls les `exchCode` de ce tableau sont gardés.
- **Bourse principale** (rang 0) selon les deux premières lettres de l'ISIN : FR→FP, DE→GY, NL→NA, BE→BB, IT→IM, ES→SM, CH→SW, GB→LN, US→US. Pour les autres (IE, LU, …) : premier disponible dans l'ordre FP, GY, NA, IM, LN, US. Les autres bourses gardées prennent les rangs suivants dans ce même ordre.
- Vérification : demander à Yahoo 5 jours en `1d` pour le symbole de rang 0 ; en cas d'erreur, passer au rang suivant. Aucun ne répond : le titre n'a pas de graphique (§ 7.3).
- **Crypto** : symbole Binance = `<symbole Trade Republic>EUR` (ex. `BTCEUR`). Le symbole Trade Republic se lit dans la fiche du titre (champ établi au lot 4). Vérifier avec 1 bougie `1d` ; si erreur : pas de graphique.

---

## 5. Base de données (`db/schema.sql`)

Fichier : `%APPDATA%\mon-suivi\mon-suivi.db` (dossier obtenu par `app.path().app_data_dir()`).
À l'ouverture : `PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;`. Version du schéma dans `PRAGMA user_version` (version 1 = ce schéma).

```sql
CREATE TABLE settings(
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE accounts(
  id    TEXT PRIMARY KEY,          -- TR securities account number; 'CRYPTO' for the crypto bucket
  kind  TEXT NOT NULL CHECK (kind IN ('PEA','CTO','CRYPTO')),
  label TEXT NOT NULL
);

CREATE TABLE instruments(
  isin         TEXT PRIMARY KEY,
  name         TEXT NOT NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('STOCK','ETF','CRYPTO','OTHER')),
  tr_exchange  TEXT,               -- exchange id used for the TR ticker, e.g. 'LSX'
  tr_symbol    TEXT,
  pea_eligible INTEGER,            -- 1, 0, or NULL when unknown
  updated_at   INTEGER NOT NULL    -- unix seconds UTC
);

CREATE TABLE chart_sources(
  isin      TEXT NOT NULL REFERENCES instruments(isin),
  source    TEXT NOT NULL CHECK (source IN ('YAHOO','BINANCE')),
  symbol    TEXT NOT NULL,
  exch_code TEXT,
  label     TEXT NOT NULL,
  currency  TEXT,
  rank      INTEGER NOT NULL,
  PRIMARY KEY (isin, source, symbol)
);

CREATE TABLE chart_choice(
  isin   TEXT PRIMARY KEY REFERENCES instruments(isin),
  source TEXT NOT NULL,
  symbol TEXT NOT NULL
);

CREATE TABLE candles(
  source   TEXT NOT NULL,
  symbol   TEXT NOT NULL,
  interval TEXT NOT NULL CHECK (interval IN ('1m','5m','15m','1h','1d')),
  ts       INTEGER NOT NULL,       -- candle open time, unix seconds UTC
  o REAL NOT NULL, h REAL NOT NULL, l REAL NOT NULL, c REAL NOT NULL, v REAL NOT NULL,
  PRIMARY KEY (source, symbol, interval, ts)
) WITHOUT ROWID;

CREATE TABLE candle_fetch(
  source     TEXT NOT NULL,
  symbol     TEXT NOT NULL,
  interval   TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (source, symbol, interval)
);

CREATE TABLE watchlist(
  isin     TEXT PRIMARY KEY,
  position INTEGER NOT NULL
);

CREATE TABLE transactions(
  id         TEXT PRIMARY KEY,     -- TR transaction id
  account_id TEXT NOT NULL REFERENCES accounts(id),
  ts         INTEGER NOT NULL,     -- unix seconds UTC
  kind       TEXT NOT NULL CHECK (kind IN ('BUY','SELL','DIVIDEND','IGNORE')),
  tr_type    TEXT NOT NULL,        -- raw TR type, kept for audit
  isin       TEXT,
  shares     REAL,
  price      REAL,
  amount     REAL NOT NULL,        -- always positive, in EUR (see § 6.1)
  fee        REAL NOT NULL DEFAULT 0,
  tax        REAL NOT NULL DEFAULT 0,
  raw        TEXT NOT NULL         -- original row as JSON
);
CREATE INDEX ix_transactions_isin ON transactions(isin, ts);

CREATE TABLE tr_daily_close(
  isin  TEXT NOT NULL,
  day   TEXT NOT NULL,             -- 'YYYY-MM-DD', Paris calendar day
  close REAL NOT NULL,             -- EUR, TR price
  PRIMARY KEY (isin, day)
) WITHOUT ROWID;

CREATE TABLE tr_positions(
  account_id TEXT NOT NULL REFERENCES accounts(id),
  isin       TEXT NOT NULL,
  qty        REAL NOT NULL,
  synced_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, isin)
);

CREATE TABLE alerts(
  id           INTEGER PRIMARY KEY,
  isin         TEXT NOT NULL,
  direction    TEXT NOT NULL CHECK (direction IN ('ABOVE','BELOW')),
  price        REAL NOT NULL,
  created_at   INTEGER NOT NULL,
  triggered_at INTEGER
);

CREATE TABLE app_errors(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP')),
  topic   TEXT NOT NULL,           -- e.g. 'ticker', 'aggregateHistoryLight', 'export'
  message TEXT NOT NULL
);
```
- Toutes les requêtes passent par `db/repo.rs`, avec paramètres liés (`?1`, `?2`…). Aucune requête construite par concaténation de texte.
- Une seule connexion SQLite, protégée par un `std::sync::Mutex`, utilisée depuis `tokio::task::spawn_blocking`.
- Écritures en lot dans une transaction (bougies, opérations, cours de clôture).
- `app_errors` : ne garder que les 500 dernières lignes (suppression des plus anciennes à chaque insertion).

---

## 6. Règles de calcul (`domain/`)

### 6.1 Classement des opérations (`classify.rs`)
Chaque opération Trade Republic reçoit un `kind` :
- `BUY` : achat, exécution de plan d'épargne, achat par arrondi ou « Saveback ». `amount` = total payé **frais compris**.
- `SELL` : vente. `amount` = montant net reçu, **après** frais et impôts.
- `DIVIDEND` : dividende, distribution. `amount` = montant net reçu après impôts.
- `IGNORE` : tout le reste (virements, intérêts du compte espèces, carte, frais divers).

La correspondance exacte « type Trade Republic → kind » est écrite au lot 4 dans `docs/tr-correspondances.md`, validée par l'utilisateur, puis recopiée telle quelle dans une table `match` de `classify.rs`. Un type inconnu → `IGNORE` + une ligne dans `app_errors` (topic `classify`, message `Type d'opération inconnu : <type>`).

### 6.2 Positions et prix de revient (`positions.rs`)
Méthode du prix moyen pondéré, par compte et par titre, opérations triées par date :
- Achat de q titres pour un montant M : `pru = (pru × qte + M) / (qte + q)` ; `qte += q`.
- Vente de q titres : `qte -= q` ; `pru` inchangé ; gain réalisé = montant net − `pru × q`.
- Si `qte` revient à moins de 1e-9 : `qte = 0`, `pru = 0`.
- Dividendes reçus = somme des `DIVIDEND` du titre dans ce compte.

**Contrôle** : après chaque synchronisation, comparer `qte` calculée et `tr_positions.qty`. Si l'écart dépasse 1e-6 : ligne dans `app_errors` (source `APP`, topic `positions`, message `Écart de quantité sur <nom> : calcul <a>, Trade Republic <b>`). La valeur actuelle utilise toujours la quantité Trade Republic. Un ordre passé apparaît tout de suite dans les positions mais plus tard dans l'export : l'écart n'est signalé que s'il dure depuis 2 heures au moins, et une seule fois tant que les deux quantités ne changent pas. Les écarts vus et l'heure de leur apparition sont gardés dans `settings` (clé `positions.gaps`), d'un lancement à l'autre. Cette ligne ne rend pas rouge le voyant « Un service ne répond plus » : elle ne dit rien d'un service.

**Test obligatoire** : achat 10 pour 1001 € → pru 100,10 ; achat 10 pour 1201 € → pru 110,10, qte 20 ; vente 5 → pru 110,10, qte 15.

### 6.3 Valeur du portefeuille
- Valeur à la clôture du jour J : `V(J) = Σ qte_i(J) × close_i(J)`, avec `qte_i(J)` = quantité après toutes les opérations du jour J (heure de Paris) et `close_i(J)` = `tr_daily_close` du jour J, ou à défaut du dernier jour précédent disponible.
- Valeur maintenant : quantité Trade Republic × dernier cours Trade Republic reçu en direct. Sans cours en direct (pas connecté) : dernière clôture, et l'écran affiche « (cours de clôture) » après le total.
- Périmètre : « Tous », ou un compte (PEA, CTO, Crypto).

### 6.4 Gains par période (`perf.rs`)
Pour une période ]t0, t1] :
- `F` = Σ des `BUY.amount` − Σ des `SELL.amount` des opérations avec t0 < ts ≤ t1 ;
- `D` = Σ des `DIVIDEND.amount` avec t0 < ts ≤ t1 ;
- **Gain** = `V(t1) − V(t0) − F + D` ;
- **Pourcentage** (méthode de Dietz modifiée) = Gain / (`V(t0)` + Σ wₖ × Fₖ), où Fₖ est le flux de chaque opération (+ achat, − vente) et wₖ = (t1 − tsₖ) / (t1 − t0). Si le dénominateur ≤ 0 : afficher « — ».

Bornes (t1 = maintenant pour toutes) :
| Libellé affiché | t0 |
|---|---|
| Aujourd'hui | clôture du dernier jour de bourse avant aujourd'hui |
| Cette semaine | clôture du dernier jour de bourse avant le lundi de la semaine en cours |
| Ce mois-ci | clôture du dernier jour de bourse du mois précédent |
| Depuis le 1er janvier | clôture du dernier jour de bourse de l'année précédente |
| Sur 1 an | clôture du dernier jour de bourse au plus tard à la même date l'an dernier |
| Depuis l'origine | 1 seconde avant la première opération ; `V(t0) = 0` |

« Jour de bourse » = jour présent dans `tr_daily_close` pour au moins un titre du périmètre.

**Tests obligatoires** (périmètre d'un seul titre) :
- J1 : achat 10 pour 1001 €, clôture 100 ; J2 : clôture 110 ; J3 : vente 5 pour 599 € nets, dividende 10 €, clôture 120.
- Période « clôture J1 → clôture J3 » : Gain = **209,00 €**, pourcentage = **20,90 %**.
- Période « depuis l'origine » jusqu'à la clôture J3 : Gain = **208,00 €**.

### 6.5 Bougies hebdomadaires (`market/candles.rs`)
Calculées depuis les bougies `1d` : semaine du lundi au dimanche (heure de Paris) ; ouverture = première ouverture, haut = maximum, bas = minimum, clôture = dernière clôture, volume = somme ; heure = lundi 00:00 Paris.

### 6.6 Indicateurs (`indicators.rs`)
Entrée : liste des clôtures. Sortie : liste de même longueur, valeur absente (`None`) tant que le calcul n'est pas possible.
- **MM n** (moyenne mobile simple) : moyenne des n dernières clôtures.
- **MME n** (moyenne mobile exponentielle) : α = 2 / (n + 1) ; première valeur à l'indice n−1 = MM n ; ensuite `e = c × α + e_préc × (1 − α)`.
- **Bollinger 20, 2** : milieu = MM 20 ; haut/bas = milieu ± 2 × écart type de population (division par n) des 20 dernières clôtures.
- **RSI 14** (Wilder) : pour i de 1 à 14, moyennes simples des hausses et des baisses (divisées par 14) ; ensuite `moy = (moy × 13 + valeur) / 14` ; RSI = 100 − 100 / (1 + hausses/baisses) ; 100 si baisses = 0 ; première valeur à l'indice 14.
- **MACD 12, 26, 9** : MACD = MME 12 − MME 26 ; signal = MME 9 calculée sur la suite des valeurs MACD disponibles ; histogramme = MACD − signal.
- **Volume** : volume de chaque bougie (pas de calcul).

**Tests obligatoires** — clôtures :
`44.34, 44.09, 44.15, 43.61, 44.33, 44.83, 45.10, 45.42, 45.84, 46.08, 45.89, 46.03, 45.61, 46.28, 46.28, 46.00, 46.03, 46.41, 46.22, 45.64`

| Calcul | Indice | Attendu (à 1e-4 près) |
|---|---|---|
| MM 5 | 4 | 44.1040 |
| MM 5 | 19 | 46.0600 |
| MME 10 | 9 | 44.7790 |
| MME 10 | 19 | 45.8704 |
| Bollinger 20 haut / milieu / bas | 19 | 47.1153 / 45.4090 / 43.7027 |
| RSI 14 | 14 | 70.4641 |
| RSI 14 | 19 | 57.9150 |
| MACD 3, 6, 4 : MACD / signal / histogramme | 19 | −0.0635 / 0.0417 / −0.1053 |
| MACD 3, 6, 4 : premier indice où le signal existe | — | 8 |

---

## 7. Écran

### 7.1 Apparence (`styles/theme.css`)
Recopier **exactement** les variables de `maquettes/commun.css` (`--fond`, `--panneau`, `--panneau-2`, `--trait`, `--texte`, `--texte-2`, `--texte-3`, `--laiton`, `--hausse`, `--baisse`, `--mm1`, `--mm2`, `--pea`, `--cto`, `--crypto`) et ses règles générales (`body`, `.num`, `.hausse`, `.baisse`, `.discret`, `.tres-discret`, `button`, `:focus-visible`, `.tip`, `.puce`, `.badge`, `.badge.pea`, `.segments`, règle de mouvement réduit). Sauf `.retour`, qui n'existe pas dans l'application.
Polices : `@fontsource/barlow` (400, 500, 600) et `@fontsource/barlow-semi-condensed` (400, 500, 600), importées dans `main.ts`. Aucune police chargée depuis Internet.

`styles/app.css` : recopier à l'identique toutes les règles du bloc `<style>` de `maquettes/ac-poste-et-focus.html`. Ajouter uniquement les règles nécessaires aux éléments absents de la maquette (boutons d'unité, étoile « Suivre », menu des indicateurs, champ d'alerte, panneau des erreurs, écran de connexion), en réutilisant les mêmes variables et les classes `.segments`, `.badge`, `.indic button`.

### 7.2 Fenêtre (`tauri.conf.json`)
- `productName` : `Mon suivi` ; `identifier` : `fr.perso.monsuivi`.
- Fenêtre : titre `Mon suivi`, 1600 × 900, minimum 1200 × 700, centrée, fond `#121821`.
- Sécurité : `"csp": "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:"`. L'écran ne contacte **aucun** serveur : tout passe par le cœur Rust.
- `capabilities/default.json` : `core:default`, `notification:default`. Rien d'autre.

### 7.3 Mode poste de travail (identique à la maquette, avec ces précisions)
**Barre du haut** (`topbar.ts`) :
- « Mon suivi » ; champ « Rechercher parmi les titres disponibles chez Trade Republic » + `Ctrl K` (ouvre la recherche) ; indicateur d'état (§ 7.6) ; total du portefeuille et gain du jour, comme la maquette.

**Liste de gauche** (`watchlist.ts`) :
- Filtres : Tout, PEA, CTO, Crypto, Suivis.
- Groupes « Dans mon PEA », « Dans mon CTO », « Dans mon Crypto » (titres détenus), « Suivis » (liste à surveiller Trade Republic, sans les titres détenus).
- Chaque ligne : nom, bourse principale (libellé du § 4.5, ou « Crypto » ; vide si aucun graphique), petite courbe de la journée (de la clôture précédente Trade Republic au cours en direct, verte ou rouge comme la variation), cours Trade Republic en direct, variation du jour (cours / clôture précédente Trade Republic − 1).
- Cours en direct regroupés : l'écran est mis à jour au plus toutes les 250 ms.

**Centre** (`chartView.ts`) :
- En-tête : nom ; ISIN (ou « Crypto-monnaie ») ; badge « Éligible PEA » si `pea_eligible = 1` ; badge « Dans mon <compte> » si détenu ; bouton étoile « Suivre » / « Ne plus suivre » (ajoute ou retire de la liste Trade Republic) ; cours et variation du jour ; liste « Cours affichés » (bourses de `chart_sources` par rang, dernière ligne « Rechercher à nouveau les bourses ») ; bouton « Plein écran F ».
- Ligne sous l'en-tête : `Graphique : cours <bourse>. Gains : prix Trade Republic.`
- **Périodes** : 1J, 5J, 1M, 3M, 6M, YTD, 1A, 2A, 5A, Max. Un clic règle la zone visible **et** l'unité : 1J→1 min, 5J→5 min, 1M→1 h, 3M→1 h, 6M→Jour, YTD→Jour, 1A→Jour, 2A→Jour, 5A→Semaine, Max→Semaine.
- **Unité** (à droite des périodes, mêmes boutons segmentés) : 1 min, 5 min, 15 min, 1 h, Jour, Semaine. Changer d'unité garde la période. Si l'unité ne couvre pas toute la période (ex. 1 min sur 3M), afficher ce qui existe et le texte « Historique disponible : <n> jours » sous le graphique.
- **Indicateurs** : pastilles « MM 20 », « MM 50 », « Bollinger 20 », « RSI 14 », « Volume », « Mes achats et ventes », puis « Ajouter un indicateur ». Ce bouton ouvre `indicatorMenu.ts` : MM (période à saisir, 2 à 400), MME (période, 2 à 400), Bollinger 20, RSI 14, MACD 12 26 9. Chaque pastille a une croix pour la retirer. La liste des indicateurs est enregistrée dans `settings` (clé `ui.indicators`, JSON) et commune à tous les titres. Au premier lancement : MM 20, MM 50, RSI 14, Volume, Mes achats et ventes.
- Couleurs : MM et MME prennent dans l'ordre `--mm1`, `--laiton`, `--mm2`, puis `--texte-2` ; RSI `--mm2` ; MACD ligne `--mm1`, signal `--laiton`, histogramme `--hausse`/`--baisse` ; Bollinger : lignes `--texte-3`.
- **Graphique** avec `lightweight-charts` 5.3 :
  - `createChart` : fond `#121821`, texte `#9aa5b4`, police Barlow Semi Condensed 12 px, grille `rgba(43,54,68,0.55)`, axe des prix à droite, réticule en pointillés `#6b7686`.
  - Bougies : `chart.addSeries(CandlestickSeries, { upColor:'#35b97a', downColor:'#e5584f', borderVisible:false, wickUpColor:'#35b97a', wickDownColor:'#e5584f' })`.
  - Volume : `HistogramSeries` dans le volet des prix, `priceScaleId: ''`, `scaleMargins: { top: 0.84, bottom: 0 }`, couleur de la bougie à 22 % d'opacité.
  - MM, MME, Bollinger : `LineSeries`, épaisseur 2 (Bollinger 1), dans le volet des prix.
  - RSI : `LineSeries` dans le volet 1 (`chart.addSeries(LineSeries, opts, 1)`), lignes de prix à 30 et 70 en pointillés. MACD : volet suivant (MACD, signal, histogramme). Hauteur des volets secondaires : 20 % chacun.
  - Mes achats et ventes : `createSeriesMarkers(serieBougies, marques)` ; achat = `arrowUp` sous la bougie, `--hausse` ; vente = `arrowDown` au-dessus, `--baisse`. Prix de revient : `serieBougies.createPriceLine({ price, color:'#d4ae5a', lineStyle: LineStyle.Dashed, lineWidth: 1, title:'Mon prix de revient' })`, seulement si le titre est détenu.
  - Heure : unités Jour et Semaine → temps `'YYYY-MM-DD'` (jour de Paris) ; unités infra-journalières → secondes UTC + décalage de Paris à cette date, pour afficher l'heure de Paris.
  - Infobulle au survol (même contenu que la maquette : date, ouverture, plus haut, plus bas, clôture et variation, valeurs des indicateurs, « Mon achat » / « Ma vente » le cas échéant), via `chart.subscribeCrosshairMove`.
  - Molette = zoom (comportement normal de la bibliothèque).
  - **Si ça échoue** (une fonction ci-dessus n'existe pas sous ce nom) : lire `node_modules/lightweight-charts/dist/typings.d.ts`, utiliser la fonction équivalente de la version installée, noter la correspondance dans `app/docs/blocages.md`. Ne pas changer de bibliothèque.
- **Titre sans graphique** (aucune bourse ne répond) : à la place du graphique, le texte « Aucun cours de bourse trouvé pour ce titre. Les gains restent calculés avec les prix Trade Republic. » et le bouton « Rechercher à nouveau les bourses ».
- **Mise à jour des bougies** du titre affiché : unité ≤ 1 h → nouvelle demande des dernières bougies toutes les 60 s (Binance : 30 s) ; Jour/Semaine → toutes les 5 min. Uniquement pour le titre affiché, uniquement fenêtre visible.

**Panneau de droite** (`gainsPanel.ts`) : identique à la maquette « Mes gains » : choix Tous/PEA/CTO/Crypto, les 6 périodes du § 6.4 (gain en euros et pourcentage), courbe de la valeur sur 1 an (`AreaSeries`, couleur `--mm1`), table « Positions » (Titre, Valeur, Gain en %) ; clic sur une ligne = ouvrir le titre.

### 7.4 Mode plein écran (touche F)
Identique à la maquette :
- **F** (hors champ de saisie) ou bouton « Plein écran » : bascule ; **Échap** : revient au poste de travail.
- Ruban du haut (`ribbon.ts`) : « Quitter le plein écran Échap », « Chercher Ctrl K », puis un bloc par titre de la liste (détenus puis suivis) avec nom, cours, variation, petite courbe.
- Panneau de droite (`focusPanel.ts`) :
  - « Ma position dans mon <compte> » : valeur, gain depuis l'achat (€ et %), Quantité, Prix de revient, Gain aujourd'hui, Dividendes reçus. Titre non détenu : « Tu ne détiens pas ce titre. »
  - « Mes opérations sur ce titre » : achats et ventes, du plus récent au plus ancien (date, quantité, montant). Aucune : « Aucune opération. »
  - « Mes alertes de cours » : liste des alertes actives (« Si le cours dépasse 64,00 € » / « Si le cours passe sous 52,00 € ») avec une croix pour supprimer ; champ prix + boutons « Dépasse » et « Passe sous » pour en ajouter une.
- Le titre, la période, l'unité et les indicateurs restent les mêmes en changeant de mode.

### 7.5 Recherche (`palette.ts`, Ctrl K, dans les deux modes)
- Identique à la maquette. Saisie → recherche Trade Republic (`neonSearch`) 250 ms après la dernière frappe ; au plus 20 résultats.
- Chaque résultat : nom ; ISIN ; bourse principale si déjà connue ; badge « Éligible PEA » si connu ; badge « Dans mon <compte> » si détenu ; cours et variation s'ils sont connus.
- Flèches haut/bas, Entrée = ouvrir le titre, **Ctrl Entrée** = ajouter aux suivis, Échap = fermer.
- Aucun résultat : « Aucun titre de ce nom n'est disponible chez Trade Republic. »
- Pied : « Seuls les titres disponibles chez Trade Republic apparaissent. Entrée pour ouvrir, Ctrl Entrée pour suivre, Échap pour fermer. »

### 7.6 État des connexions et changements côté Trade Republic (`statusPanel.ts`)
Indicateur dans la barre du haut (et à gauche du ruban en plein écran) :
- point vert « Trade Republic connecté » ;
- point orange « Reconnexion… » (connexion perdue, nouvel essai en cours) ;
- point orange « Confirme la connexion sur ton téléphone » (connexion v2 en attente) ;
- point rouge « Un service ne répond plus » dès qu'une ligne a été ajoutée à `app_errors` dans les 10 dernières minutes.

Un clic ouvre un panneau listant les 20 dernières lignes de `app_errors` (heure de Paris, service, demande, message) et un bouton « Fermer ».
**Règle** : toute réponse `E` du canal Trade Republic, tout code HTTP ≥ 400, tout JSON dont un champ attendu manque, toute erreur Yahoo/Binance/OpenFIGI → une ligne `app_errors` avec le nom exact de la demande (`topic`) et le message brut tronqué à 500 caractères (sans aucun secret).

### 7.7 Connexion (`loginView.ts`)
- Premier lancement (pas d'identifiants) : écran plein « Connexion à Trade Republic » : champ « Numéro de téléphone » (indicatif +33 prérempli), champ « Code PIN » (masqué, 4 chiffres), bouton « Se connecter ». Texte sous le bouton : « Ton numéro et ton code sont enregistrés dans le coffre sécurisé de Windows. »
- Après envoi : « Confirme la connexion dans l'application Trade Republic sur ton téléphone. » et le temps restant.
- Si Trade Republic demande un code d'application d'authentification : champ « Code de ton application d'authentification » + « Valider ».
- Erreurs affichées : `VALIDATION_CODE_INVALID` → « Code incorrect. » ; `TOO_MANY_REQUESTS` → « Trop d'essais. Réessaie dans quelques minutes. » ; délai dépassé → « Connexion non confirmée à temps. » + bouton « Réessayer » ; autre → « La connexion a échoué : <code> » + bouton « Réessayer ».
- Menu de l'indicateur d'état : « Se déconnecter et oublier mes identifiants » → `clear_all` puis écran de connexion.
- Lancements suivants : l'écran principal s'affiche **tout de suite** avec les données en cache ; la connexion se fait en fond.

### 7.8 Appels entre écran et cœur Rust (`commands.rs` ↔ `api.ts`)
Noms et formes imposés (Rust en `snake_case`, champs JSON en `camelCase` via `#[serde(rename_all = "camelCase")]`) :

| Commande | Entrée | Sortie |
|---|---|---|
| `auth_status` | — | `{ state: 'loggedOut'\|'waitingConfirmation'\|'needsAuthenticatorCode'\|'connected'\|'reconnecting', secondsLeft?: number }` |
| `auth_login` | `{ phone, pin }` | — |
| `auth_submit_code` | `{ code }` | — |
| `auth_logout` | — | — |
| `watchlist_get` | — | `WatchItem[]` : `{ isin, name, group: 'PEA'\|'CTO'\|'CRYPTO'\|'WATCH', exchangeLabel?, price?, dayChangePct? }` |
| `day_sparks` | — | `{ [isin]: number[] }` : clôture précédente, cours de la journée, cours actuel |
| `watchlist_add` / `watchlist_remove` | `{ isin }` | — |
| `search` | `{ query }` | `SearchHit[]` : `{ isin, name, exchangeLabel?, peaEligible?, heldIn?, price?, dayChangePct? }` |
| `instrument_get` | `{ isin }` | `{ isin, name, kind, peaEligible?, heldIn?, watched, price?, dayChangePct?, sources: {source, symbol, label, rank}[], chosen?: {source, symbol} }` |
| `chart_choose_source` | `{ isin, source, symbol }` | — |
| `chart_refresh_sources` | `{ isin }` | même sortie que `instrument_get` |
| `chart_data` | `{ isin, unit: '1m'\|'5m'\|'15m'\|'1h'\|'1d'\|'1w', indicators: IndicatorSpec[] }` | `{ candles: {t,o,h,l,c,v}[], indicators: {id, lines: {name, values:(number\|null)[]}[]}[], trades: {t, side:'BUY'\|'SELL', qty, amount}[], pru?, availableDays }` |
| `portfolio_summary` | `{ scope: 'ALL'\|'PEA'\|'CTO'\|'CRYPTO' }` | `{ total, totalIsClose, today: {gain, pct?}, periods: {label, gain, pct?}[], curve: {day, value}[], positions: {isin, name, value, gainPct}[] }` |
| `position_detail` | `{ isin }` | `{ account?, qty, pru, value, gain, gainPct?, gainToday, dividends, trades: {ts, side, qty, amount}[] } \| null` |
| `alerts_list` | `{ isin }` | `{ id, direction, price }[]` |
| `alert_add` | `{ isin, direction, price }` | — |
| `alert_remove` | `{ id }` | — |
| `errors_recent` | — | `{ ts, source, topic, message }[]` |
| `settings_get` / `settings_set` | `{ key }` / `{ key, value }` | `string \| null` / — |

`IndicatorSpec` = `{ id: string, kind: 'SMA'\|'EMA'\|'BOLL'\|'RSI'\|'MACD', period?: number }`. Volume et « Mes achats et ventes » ne sont pas des indicateurs calculés : ils viennent de `candles` et `trades`.

Événements du cœur vers l'écran (`events.rs`) :
| Événement | Contenu | Fréquence |
|---|---|---|
| `prices` | `{ isin, price, dayChangePct }[]` | regroupé, au plus toutes les 250 ms |
| `status` | sortie de `auth_status` | à chaque changement |
| `sync-done` | `{ what: 'portfolio'\|'transactions'\|'closes'\|'watchlist' }` | à la fin de chaque synchronisation |
| `candles-updated` | `{ isin, unit }` | après une mise à jour des bougies du titre affiché |
| `alert-triggered` | `{ isin, name, direction, price }` | quand une alerte se déclenche |
| `errors-changed` | — | après chaque ajout dans `app_errors` |

État mémorisé dans `settings` et restauré au démarrage : `ui.isin`, `ui.mode` (`desk`/`focus`), `ui.period`, `ui.unit`, `ui.scope`, `ui.indicators`.

### 7.9 Synchronisation (`sync.rs`)
Au démarrage, une fois connecté, **dans cet ordre** :
1. Comptes (`accountPairs`, `relationships/detailed`) → `accounts` (correspondance du lot 4).
2. Positions de chaque compte (`compactPortfolioByType`) → `tr_positions`, `instruments`.
3. Liste à surveiller (`watchlist`) → `watchlist`.
4. Fiche (`instrument`) et éligibilité de chaque titre détenu ou suivi sans fiche de moins de 7 jours → `instruments`.
5. Bourses (`resolver.rs`) des titres sans `chart_sources`.
6. Opérations (export CSV, sinon secours timeline) depuis la dernière opération connue moins 7 jours → `transactions` (insertion ou remplacement par `id`).
7. Clôtures Trade Republic 1 an (`aggregateHistoryLight`) des titres détenus à un moment des 13 derniers mois → `tr_daily_close`.
8. Abonnement `ticker` de tous les titres détenus et suivis.

Ensuite : étapes 2 et 6 toutes les 30 min ; étape 7 toutes les 6 h ; contrôle des alertes à chaque cours reçu (§ 7.10).

### 7.10 Alertes (`alerts.rs`)
À chaque cours Trade Republic reçu : alerte active `ABOVE` et cours ≥ prix, ou `BELOW` et cours ≤ prix → `triggered_at = maintenant`, notification Windows (titre : nom du titre ; texte : « Le cours a dépassé 64,00 € » ou « Le cours est passé sous 52,00 € ») et événement `alert-triggered`. Une alerte déclenchée ne se redéclenche pas et disparaît de la liste.

### 7.11 Formatage (`format.ts`)
Reprendre les fonctions de `maquettes/commun.js` : `eur`, `signe`, `eurSigne`, `pct`, `sens`, `dateFr`, mois abrégés. Le signe moins est `−` (U+2212). Les quantités ont au plus 4 décimales.

### 7.12 Journal
`tracing` vers `%APPDATA%\mon-suivi\logs\mon-suivi.log`, un fichier par jour (`tracing_appender::rolling::daily`), heures en temps universel, niveau `info` par défaut. Jamais de téléphone, PIN, cookie, IBAN, nom de personne.

---

## 8. Lots

Chaque lot se termine par : vérifications → commit `Lot N : <titre>`.
Commandes de vérification (dans `C:\Perso\TradeApp\app`) :
```powershell
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
npx tsc --noEmit
```
(Avant le lot 1, ces commandes ne s'appliquent pas.)

---

### Lot 0 — Préparation du poste
1. Vérifier `rustc --version`, `cargo --version`, `node --version`. Si Rust manque : ⛔ ARRÊT, demander à l'utilisateur d'installer Rust depuis https://rustup.rs et les « Microsoft C++ Build Tools » (charge « Développement Desktop en C++ »).
2. Dans `C:\Perso\TradeApp` : `git init`, fichier `.gitignore` avec :
   ```
   app/node_modules/
   app/dist/
   app/src-tauri/target/
   ref/
   ```
3. Copier pytr pour lecture : `git clone --depth 1 https://github.com/pytr-org/pytr.git ref/pytr`. Noter le numéro du commit cloné dans `app/docs/blocages.md` (section « Références »).
4. Commit `Lot 0 : préparation`.

**Terminé quand** : Rust, cargo et Node répondent ; `ref/pytr/pytr/api.py` existe ; le dépôt a un premier commit.

---

### Lot 1 — Squelette de l'application
1. Dans `C:\Perso\TradeApp` : `npm create tauri-app@4.7.5 app -- --template vanilla-ts --manager npm --yes`.
   **Si ça échoue** (options refusées) : lancer `npm create tauri-app@4.7.5` en interactif avec : nom `app`, identifiant `fr.perso.monsuivi`, langage TypeScript, gestionnaire npm, modèle Vanilla, saveur TypeScript.
2. Fixer les versions npm du § 3.2 dans `package.json` ; `npm install`.
3. Remplacer `src-tauri/Cargo.toml` par celui du § 3.3. Créer l'arborescence du § 2 : chaque fichier contient seulement le minimum pour compiler (modules Rust déclarés et vides, fichiers TypeScript vides). Le contenu arrive dans les lots suivants.
4. `tauri.conf.json` et `capabilities/default.json` selon § 7.2. Enregistrer le module de notification dans `lib.rs` (`tauri_plugin_notification::init()`).
5. `theme.css` et `app.css` selon § 7.1. `index.html` : la structure HTML de la maquette `ac-poste-et-focus.html` (balise `<div class="app" id="app">` et son contenu, la palette), **sans** les blocs `<script>` ni le lien « Toutes les maquettes ».
6. Installer le fournisseur de chiffrement réseau (§ 3.3) au début de `run()`.

**Terminé quand** : `npm run tauri dev` ouvre la fenêtre « Mon suivi » qui montre la disposition vide du poste de travail aux couleurs de la maquette ; les commandes de vérification passent.

---

### Lot 2 — Fondations du cœur
1. `error.rs` : type `AppError` (`thiserror`) avec les cas `Db`, `Http`, `Tr { topic, message }`, `Market { source, message }`, `Secret`, `NotConnected`, `Invalid(String)` ; conversion en texte pour l'écran (sans secret).
2. Journal selon § 7.12, initialisé au démarrage.
3. `db/mod.rs` : ouverture, pragmas, création du schéma § 5 si `user_version = 0`, puis `user_version = 1`. `db/repo.rs` : fonctions de lecture/écriture de chaque table, utilisées par les lots suivants (les écrire au fur et à mesure des besoins, pas d'avance).
4. `secrets.rs` selon § 4.1.7.
5. `state.rs` : structure `AppState` (base, client HTTP partagé avec magasin de cookies, état de connexion) gérée par Tauri (`app.manage`).
6. Commandes `settings_get`, `settings_set`, `errors_recent` et la fonction interne `record_error(source, topic, message)` qui écrit dans `app_errors` (avec la limite de 500) et émet `errors-changed`.
7. Tests : création du schéma sur une base en mémoire ; `record_error` garde 500 lignes au plus ; découpage/recollage des cookies en morceaux de 1000 caractères (fonction pure, testée sans le coffre Windows).

**Terminé quand** : l'application démarre et crée `%APPDATA%\mon-suivi\mon-suivi.db` avec toutes les tables ; tests verts ; vérifications OK.

---

### Lot 3 — Client Trade Republic
1. `tr/device.rs` : en-têtes et JSON appareil (§ 4.1.2). Test : le JSON contient exactement les 10 clés.
2. `tr/auth.rs` : connexion v2, saisie du code d'authentification, maintien de session, reprise au démarrage (§ 4.1.3, § 4.1.4). Émet `status` à chaque changement.
3. `tr/delta.rs` : application des différences (§ 4.1.5). **Tests obligatoires** :
   - précédent `{"a":1,"b":2}`, différence `=5\t-1\t+3\t=7` → `{"a":3,"b":2}` ;
   - précédent `x`, différence `=1\t+%22y%22` → `x"y"` ;
   - précédent vide, différence `+a+b` → `a b` ;
   - précédent `é1`, différence `=1\t-1\t+2` → `é2`.
4. `tr/ws.rs` : connexion paramétrée par numéro de protocole, `subscribe(payload) -> flux de JSON`, `unsubscribe`, codes A/D/C/E, reconnexion (§ 4.1.5). Toute réponse `E` → `record_error("TRADE_REPUBLIC", <type demandé>, <contenu brut>)`.
5. `tr/topics.rs` : une fonction par ligne du tableau § 4.1.6, renvoyant du JSON brut (`serde_json::Value`) à ce stade. **Aucune autre demande.**
6. Commandes `auth_status`, `auth_login`, `auth_submit_code`, `auth_logout`.
7. `loginView.ts` (§ 7.7) et indicateur d'état minimal dans la barre du haut.

⛔ ARRÊT : demander à l'utilisateur de lancer `npm run tauri dev`, de se connecter et de confirmer sur son téléphone. Montrer l'indicateur vert. Puis lui demander de fermer et relancer l'application : la connexion doit reprendre **sans** nouvelle confirmation.

**Terminé quand** : connexion, reprise sans confirmation, déconnexion « oublier mes identifiants » fonctionnent ; tests verts ; vérifications OK.

---

### Lot 4 — Relevé des réponses Trade Republic
But : connaître la forme exacte des réponses avant d'écrire les modèles.
1. `src/bin/tr_discovery.rs` : programme en ligne de commande qui réutilise `secrets.rs`, `tr/auth.rs`, `tr/ws.rs`, `tr/topics.rs` et enregistre une réponse de chaque demande du § 4.1.6 dans `app/docs/tr-samples/<demande>.json` :
   - `accountPairs`, `relationships`, `account` ;
   - `compactPortfolioByType` pour **chaque** compte trouvé ;
   - `instrument`, `instrumentSuitability`, `ticker` pour : une action française du PEA, une action américaine du CTO, une crypto détenue (ou BTC si aucune) ;
   - `neonSearch` pour « total » et « bitcoin » ; `neonSearchTags` ; `watchlist` ;
   - `aggregateHistoryLight` (protocole 34, `range` `1y`) pour l'action française ;
   - `timelineTransactions` (première page) et un `timelineDetailV2` d'achat ;
   - export CSV : essayer dans l'ordre les corps `{"from":"<il y a 90 j, AAAA-MM-JJ>","to":"<aujourd'hui>"}` puis `{"startDate":"…","endDate":"…"}` ; enregistrer le premier qui aboutit (`export-request.json`, `export.csv` limité aux 30 premières lignes) ; si aucun n'aboutit, enregistrer les réponses d'erreur.
2. **Anonymisation avant écriture** : dans tout JSON et tout CSV, remplacer par `"XXX"` la valeur de toute clé ou colonne dont le nom contient (sans tenir compte des majuscules) l'un de ces mots : `iban`, `firstname`, `lastname`, `fullname`, `phone`, `email`, `address`, `birth`, `taxid`, `customerid`, `counterparty`. Remplacer les numéros de compte titres par `ACC1`, `ACC2`… (même numéro → même remplaçant). Les noms de titres, montants, frais et impôts restent intacts.
3. Lancer : `cargo run --bin tr_discovery` (l'utilisateur confirme sur son téléphone si demandé).
4. Écrire `app/docs/tr-correspondances.md` à partir des fichiers, avec **exactement** ces sections :
   - **Comptes** : comment reconnaître le PEA, le CTO et le compte crypto (champ et valeur).
   - **Positions** : chemin JSON de l'ISIN, de la quantité, du prix de revient ; repérage des crypto.
   - **Fiche titre** : chemin JSON du nom, du type, de la place à utiliser pour `ticker`, du symbole (crypto).
   - **Éligibilité PEA** : champ trouvé et ses valeurs, **ou** « aucun champ trouvé ».
   - **Cours en direct** : chemin du dernier cours et de la clôture de la veille.
   - **Recherche** : chemin des résultats, de l'ISIN, du nom, du type ; forme exacte de la demande qui a marché.
   - **Liste à surveiller** : chemin des ISIN.
   - **Historique Trade Republic** : chemin des bougies, de l'heure, de la clôture ; type des valeurs (texte ou nombre).
   - **Opérations** : source retenue (export CSV ou secours timeline) ; colonnes ou champs ; liste complète des types d'opération rencontrés avec, pour chacun, le `kind` proposé selon § 6.1.
5. ⛔ ARRÊT : montrer `tr-correspondances.md` à l'utilisateur et attendre sa validation (il peut corriger le `kind` des types d'opération).

**Si l'éligibilité PEA n'existe nulle part** : `pea_eligible` reste NULL partout, le badge « Éligible PEA » n'est jamais affiché. Ne rien inventer pour le remplacer.

**Terminé quand** : les fichiers d'exemple existent et sont anonymisés ; `tr-correspondances.md` est validé par l'utilisateur.

---

### Lot 5 — Modèles Trade Republic et synchronisation
1. `tr/models.rs` : structures `serde` qui lisent **exactement** les chemins de `tr-correspondances.md` (champs inconnus ignorés). Test de lecture de chaque fichier de `docs/tr-samples/`.
2. `tr/export.rs` : export CSV (ou secours timeline selon le lot 4) → liste d'opérations normalisées (§ 6.1). Test sur `docs/tr-samples/export.csv` ou les fichiers timeline.
3. `domain/classify.rs` : table de correspondance validée au lot 4.
4. `sync.rs` : étapes 1 à 4, 6, 7 et 8 du § 7.9 (l'étape 5 arrive au lot 6). Événements `sync-done` et `prices` (§ 7.8).
5. Commandes `watchlist_get`, `watchlist_add`, `watchlist_remove`, `search`.

**Terminé quand** : après connexion, la base contient les comptes, positions, opérations, clôtures et la liste à surveiller ; les cours arrivent ; tests verts ; vérifications OK.

---

### Lot 6 — Cours des bourses
1. `market/openfigi.rs`, `market/yahoo.rs`, `market/binance.rs` selon § 4.2 à 4.4.
2. `market/resolver.rs` selon § 4.5. **Tests** (sans réseau, sur des réponses OpenFIGI écrites dans le test) : FR0000120271 avec FP et GY → rang 0 `TTE.PA` « Euronext Paris » ; IE00B4L5Y983 avec NA:IWDA et LN:SWDA, sans FP ni GY → rang 0 `IWDA.AS` ; US0378331005 avec US:AAPL → `AAPL` ; ticker `BRK/B` sur US → `BRK-B`.
3. `market/candles.rs` : lecture du cache, demande complémentaire depuis la dernière bougie connue, écriture en lot, profondeurs du § 4.3/4.4, bougies hebdomadaires § 6.5. Fraîcheur : `1m` 60 s, `5m`/`15m` 120 s, `1h` 600 s, `1d` 300 s (via `candle_fetch`). Test des bougies hebdomadaires sur 10 jours écrits dans le test.
4. Étape 5 du § 7.9 dans `sync.rs`.
5. Commandes `instrument_get`, `chart_choose_source`, `chart_refresh_sources`.
6. Tests réseau marqués `#[ignore]` : Yahoo `TTE.PA` 5 jours `1d` ; Binance `BTCEUR` 2 bougies `1d`.

**Terminé quand** : chaque titre détenu ou suivi a ses bourses ; les bougies de toutes les unités se chargent et se mettent en cache ; tests verts ; vérifications OK.

---

### Lot 7 — Calculs
1. `domain/indicators.rs` (§ 6.6) avec les tests obligatoires.
2. `domain/positions.rs` (§ 6.2) avec le test obligatoire et le contrôle d'écart.
3. `domain/perf.rs` (§ 6.3, § 6.4) avec les tests obligatoires.
4. Commandes `chart_data`, `portfolio_summary`, `position_detail`.

**Terminé quand** : tous les tests chiffrés du § 6 passent ; vérifications OK.

---

### Lot 8 — Poste de travail
1. `api.ts` : une fonction typée par commande du § 7.8 et l'écoute des événements.
2. `format.ts` (§ 7.11), `state.ts` (état + enregistrement dans `settings`).
3. `topbar.ts`, `watchlist.ts`, `chartView.ts`, `indicatorMenu.ts`, `gainsPanel.ts` selon § 7.3.
4. Au démarrage : afficher tout de suite depuis le cache, puis mettre à jour à chaque événement.

⛔ ARRÊT : montrer l'application à l'utilisateur à côté de `maquettes/ac-poste-et-focus.html` et noter ses remarques dans `app/docs/remarques-lot8.md`. Ne corriger que les écarts avec la maquette ou ce plan ; toute autre demande de l'utilisateur est notée dans ce fichier, pas réalisée.

**Terminé quand** : l'écran correspond à la maquette avec les vraies données ; changer de titre, de période, d'unité, de bourse, d'indicateurs fonctionne ; vérifications OK.

---

### Lot 9 — Plein écran, recherche, alertes
1. `ribbon.ts`, `focusPanel.ts` (§ 7.4), touches F et Échap.
2. `palette.ts` (§ 7.5).
3. `alerts.rs` (§ 7.10), commandes `alerts_list`, `alert_add`, `alert_remove`.
4. Bouton étoile « Suivre » / « Ne plus suivre ».

**Terminé quand** : la bascule garde titre, période, unité et indicateurs ; la recherche ouvre et ajoute aux suivis ; une alerte placée juste sous le cours actuel déclenche une notification Windows ; vérifications OK.

---

### Lot 10 — État des connexions
1. `statusPanel.ts` et règles du § 7.6 (indicateur 4 états, panneau des erreurs, menu « Se déconnecter et oublier mes identifiants »).
2. Vérifier que chaque appel extérieur du code passe par `record_error` en cas d'échec (relire `tr/`, `market/`, `sync.rs`).
3. Essai : couper le réseau Wi-Fi 1 minute puis le rétablir → orange « Reconnexion… » puis vert, et les cours reprennent sans relancer l'application.

**Terminé quand** : l'essai réseau est réussi ; une erreur provoquée (symbole Yahoo inexistant via `chart_choose_source`) apparaît dans le panneau ; vérifications OK.

---

### Lot 11 — Version finale et mesures
1. `npm run tauri build` → installeur dans `src-tauri/target/release/bundle/`.
2. Mesurer sur la version installée et noter dans `app/docs/mesures.md` :
   - temps entre le double-clic et l'affichage des données en cache : **objectif < 1,5 s** ;
   - temps de changement de titre déjà en cache : **objectif < 150 ms** ;
   - mémoire totale (processus « Mon suivi » + processus WebView2 associés, Gestionnaire des tâches) après 10 minutes : **objectif < 200 Mo**.
3. Un objectif non atteint : ⛔ ARRÊT, montrer la mesure à l'utilisateur, ne rien optimiser sans son accord.

**Terminé quand** : l'installeur fonctionne ; `mesures.md` est rempli ; dernier commit fait.
