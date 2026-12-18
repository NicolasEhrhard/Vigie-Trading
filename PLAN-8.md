# Plan de construction, étape 8 : démarrer sans Trade Republic

Plan du 18 décembre 2026. Point de départ vérifié dans le dépôt : `main`, après `e8436d9` (lot 88), Vigie 0.10.1, SQLite v9. Ce plan prolonge [PLAN.md](PLAN.md) à [PLAN-7.md](PLAN-7.md). Le dernier lot numéroté est le 88.

Point de départ produit : l’étude « Vigie multi-courtiers » du 18 décembre 2026 découpe le travail en six étapes. PLAN-7 a réalisé la première, les fondations invisibles. **Ce plan couvre la deuxième : démarrer sans Trade Republic.** Trade Republic y devient une connexion parmi d’autres, gérée dans un écran Connexions.

Aujourd’hui, Vigie ne s’ouvre pas tant que Trade Republic n’est pas connecté : l’écran de connexion (`src/ui/loginView.ts`) recouvre tout. À la fin de cette étape :

- Vigie s’ouvre toujours. Sans connexion, elle montre ce que sa base contient, en disant de quand datent les données ;
- un écran **Connexions** montre chaque connexion avec son état, la date de ses données, sa valeur et ce qu’elle sait faire. On s’y connecte, on y synchronise, on s’y déconnecte ;
- la barre du haut résume l’état des connexions (« Trade Republic · à jour ») et le détaille au clic ;
- les fonctions qui demandent Trade Republic comme source de marché (recherche, liste de suivi, courbe du jour) le disent calmement au lieu d’échouer ;
- au premier lancement, Vigie ouvre l’écran Connexions au lieu d’un formulaire plein écran.

| Ordre | Chantier | Résultat vérifiable | Lots |
|---|---|---|---|
| 1 | État initial et base d’essai | Inventaire, coffre séparé pour les essais, base de démonstration | 89 |
| 2 | État des connexions | Un état par connexion, calculé en Rust, avec un événement de changement | 90 |
| 3 | Sources sans connexion | Recherche locale, réponses calmes quand Trade Republic manque | 91 |
| 4 | Ouvrir sans écran de connexion | Plus d’écran qui recouvre tout ; états vides ; premier lancement | 92 |
| 5 | Écran Connexions | Cartes, connexion à Trade Republic, ajout d’un courtier, actions | 93 |
| 6 | Barre du haut | Résumé, détail au clic, ruban du plein écran, zone de notification | 94 |
| 7 | Livraison | Recette, mesures, version 0.11.0 | 95 |

Rien ici ne lit un nouveau courtier. Le catalogue ne contient toujours que Trade Republic. L’import de relevé, puis IG, sont les étapes suivantes. Ils feront chacun l’objet d’un plan.

---

## 0. Règles pour l’exécutant

1. Reprendre les § 0 de PLAN-5 à PLAN-7, ainsi que la confidentialité de PLAN-3 § 2 : un commit local par lot « Lot N : titre », suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`. Dépôt public, sans aucune donnée personnelle, y compris dans les captures d’écran. Aucun envoi, tag ni publication. Ne pas modifier les plans antérieurs.
2. **Tout se fait sur `main`, sans branche.** La copie de travail doit être propre avant le lot 89.
3. **Les calculs ne changent pas.** La photographie de PLAN-7 § 7.1 (`cargo test photographie`) doit rester identique à chaque lot, sans réenregistrement. Ce plan change les écrans, le démarrage et l’état des connexions, jamais un chiffre.
4. Vigie reste en lecture seule vis-à-vis de tout courtier. Aucun appel nouveau à Trade Republic : la liste autorisée de `docs/connecteurs.md` et le test `tr/read_only.rs` ne changent pas. « Synchroniser maintenant » relance des lectures qui existent déjà.
5. **Aucun nom de courtier dans le code des connexions** : vue Connexions, indicateur et panneau d’état, démarrage, états vides, entrée de la palette. Seule exception, le formulaire de connexion propre à chaque courtier (§ 2, `src/ui/connexions/`). Ce code lit le catalogue, les capacités et l’état rendus par Rust. Les textes qui parlent de Trade Republic comme source de marché ne sont pas concernés : la fiche, le graphique, le Miroir ou la Fiscalité en contiennent une vingtaine aujourd’hui, et ils restent.
6. Les essais d’écran se font **uniquement** sur la base de démonstration du lot 89, avec le coffre d’essai. Jamais sur la base ni avec les identifiants de l’utilisateur.

## 1. Décisions de conception

- **D1 — Vigie s’ouvre toujours.** Plus aucun écran ne recouvre l’application. Sans connexion, les vues lisent la base comme aujourd’hui. Les cours sont alors les dernières clôtures connues, ce que la barre du haut signale déjà (« cours de clôture », `src/ui/topbar.ts`). Rien n’est inventé ni extrapolé.

- **D2 — Connexions est une vue, sans onglet.** `View` reçoit `"connexions"`. On l’ouvre par l’indicateur de la barre du haut (§ 5.3), par la palette (Ctrl K, entrée « Connexions ») et depuis les états vides. Elle n’a pas de raccourci Ctrl + chiffre et n’est pas mémorisée comme vue de démarrage : Vigie rouvre la dernière autre vue, sauf au premier lancement (D7). La liste des vues relues au démarrage (`src/state.ts`, `read("view", oneOf(…))`) ne reçoit donc pas `"connexions"`.

- **D3 — Un état par connexion, calculé en Rust.** L’écran ne déduit rien lui-même. La valeur `ConnectionStatus` est une liste fermée :

  | Valeur | Quand | Texte court |
  |---|---|---|
  | `NOT_SET_UP` | Aucun identifiant enregistré, aucun compte rattaché, jamais synchronisée | — (la connexion n’a pas de carte, voir D6) |
  | `UP_TO_DATE` | Connectée, aucune erreur récente de sa source | « À jour · 09:42 » (heure de `last_sync_at`) |
  | `CONNECTING` | Reconnexion en cours | « Reconnexion… » |
  | `ACTION_NEEDED` | Le courtier attend une confirmation ou un code | « Code demandé » ou « Confirme sur ton téléphone » |
  | `FAILING` | Connectée, mais une erreur de sa source dans les 10 dernières minutes, hors écarts de quantité | « Ne répond plus » |
  | `DISCONNECTED` | Pas connectée, mais configurée : des identifiants, des comptes ou une synchronisation passée | « Déconnecté · données du 15/12 à 18:02 » (`data_as_of`), ou « Déconnecté » sans date |

  Une connexion est **à revoir** quand son état est `ACTION_NEEDED`, `FAILING` ou `DISCONNECTED`. La fenêtre de 10 minutes et l’exclusion des écarts de quantité reprennent exactement la règle actuelle de `src/ui/statusPanel.ts` (`RECENT_SECS`, `serviceFailed`), qui passe en Rust. Pour Trade Republic, l’état vient de la session (`tr::auth`, `ConnectionState`) : `Connected` donne `UP_TO_DATE` ou `FAILING`, `Reconnecting` donne `CONNECTING`, `WaitingConfirmation` et `NeedsAuthenticatorCode` donnent `ACTION_NEEDED`, `LoggedOut` donne `DISCONNECTED` ou `NOT_SET_UP`.

- **D4 — Un événement unique.** Rust émet `connections-changed` quand l’état d’une connexion change : statut de la session, `mark_synced`, erreur enregistrée sous la source d’un courtier. L’écran relit alors `connections_list`. L’événement `status` reste pour le formulaire de connexion, qui suit pas à pas la session de Trade Republic.

- **D5 — Le rôle de source de marché reste à Trade Republic.** C’est la décision D1 de PLAN-7, inchangée. Mais l’écran ne teste jamais « Trade Republic est-il connecté ? ». Il lit un seul booléen rendu par Rust, `marketLive` : vrai quand la source de marché en temps réel répond. Aujourd’hui, il vaut l’état `Connected` de la session `tr`. Quand Yahoo prendra le relais, à l’étape de l’import, seul le calcul de ce booléen changera.

- **D6 — Configurée ou non, sans migration.** La ligne `tr` de `connections` existe dans toute base v9, même vierge. On ne la supprime pas, car les colonnes `connection_id` valent `'tr'` par défaut. Une connexion `NOT_SET_UP` n’a donc pas de carte : son courtier apparaît dans « Ajouter un courtier ». La présence d’identifiants est lue une fois au démarrage dans le coffre, puis suivie à chaque connexion et déconnexion. Elle n’est jamais relue à chaque affichage. **Aucune migration : la base reste en v9.**

- **D7 — Premier lancement.** Si aucune connexion n’est configurée et qu’aucun compte n’existe, Vigie ouvre la vue Connexions. Dans toute autre vue, une base sans compte affiche un état vide commun : « Aucun compte pour l’instant. » et un bouton « Ajouter un courtier » qui ouvre Connexions.

- **D8 — Une seule connexion par courtier, à cette étape.** Les secrets de Trade Republic portent des noms fixes (`tr.phone`, `tr.pin`, `tr.cookies.*`) et `AppState` n’a qu’une session. Une seconde connexion Trade Republic demanderait de les rendre paramétrables, ce qui n’a pas de sens avant un second courtier. Le catalogue n’offre donc un courtier dans « Ajouter un courtier » que s’il n’a pas déjà une connexion configurée.

- **D9 — Pas de suppression de données.** « Se déconnecter » efface les identifiants, comme aujourd’hui, et garde les données : Vigie continue de montrer les comptes, avec l’état `DISCONNECTED`. Retirer une connexion avec ses données est reporté à l’étape de l’import, qui en aura besoin (reprendre un relevé). Aucun bouton de cette étape ne supprime une ligne de la base.

- **D10 — Le coffre d’essai.** En version de développement, quand `VIGIE_DATA_DIR` est défini, le coffre utilise le service `mon-suivi-essai` au lieu de `mon-suivi` (`secrets.rs`). Aujourd’hui, une base d’essai ouverte avec `VIGIE_DATA_DIR` lit les vrais identifiants, se connecte au vrai compte et écrit ses données dans la base d’essai. C’est corrigé au lot 89, avant tout essai d’écran. La version publiée n’est pas concernée : elle ignore `VIGIE_DATA_DIR`.
  - Dans ces mêmes conditions seulement (développement et `VIGIE_DATA_DIR`), `VIGIE_ESSAI_ETAT` (`code`, `attente`, `reconnexion`) force l’état que la session de Trade Republic **annonce à l’écran**, sans rien envoyer. Il sert aux essais des états qu’on ne peut pas provoquer sans un vrai compte. Ce réglage est compilé seulement en développement (`#[cfg(debug_assertions)]`), et un test vérifie qu’il est sans effet sans `VIGIE_DATA_DIR`.

## 2. Fichiers et interfaces

Chemins relatifs à `app/`. « Nouveau » signale un fichier à créer. Adapter au dépôt au début de chaque lot.

| Zone | Fichiers |
|---|---|
| État des connexions | `src-tauri/src/views/connexions.rs` : `ConnectionStatus`, `ConnectionsView`, calcul de l’état. `src-tauri/src/state.rs` : identifiants présents, événement `connections-changed`. `src-tauri/src/events.rs` : l’émission. |
| Valeur par connexion | `src-tauri/src/commands.rs` : `Entry` reçoit l’identifiant de connexion de son compte (`read_entries`). La valeur d’une connexion est la somme des `Entry::value` de ses comptes. Aucun calcul nouveau. |
| Synchroniser | `src-tauri/src/sync/mod.rs` : `Request::Now`, qui relit positions et opérations. Commandes `connection_sync(id)` et `connections_sync_all()`. |
| Recherche locale | `src-tauri/src/db/repo.rs` : recherche dans `instruments` (nom, ISIN, symbole). `commands::search` l’utilise quand `marketLive` est faux. |
| Catalogue | `src-tauri/src/broker/catalogue.rs` : couleur de Trade Republic `#c3cad5` (celle de l’étude) à la place de `#2b2b2b`, à vérifier dans les deux thèmes. Nouvelle commande `catalogue_list()`. |
| Coffre d’essai | `src-tauri/src/secrets.rs`, `src-tauri/src/lib.rs` (D10). |
| Base de démonstration | Nouveau test ignoré `ecrire_base_demo` dans `src-tauri/src/photographie.rs` : écrit `mon-suivi.db` depuis `tests/photographie/base_v8.sql` dans le dossier `VIGIE_DEMO_DIR`. |
| Écran Connexions | Nouveaux `src/ui/connexionsView.ts` (la vue), `src/ui/connexions/tradeRepublic.ts` (le formulaire, repris de `loginView.ts`) et `src/ui/connexions/formulaires.ts` (la table code du catalogue → formulaire, seul endroit qui nomme un courtier). `src/ui/loginView.ts` disparaît. Styles : nouveau `src/styles/etape8.css`. |
| États vides | Nouveau `src/ui/etatVide.ts`, appelé par les vues listées au lot 89. |
| Barre du haut | `src/ui/statusPanel.ts`, `index.html` (indicateur, ruban), `src/main.ts` (démarrage, garde du clavier), `src/state.ts` (`View`), `src/ui/palette.ts`. `src-tauri/src/tray.rs` pour le texte de la zone de notification. |
| API | `src/api.ts` : `connectionsList`, `catalogueList`, `connectionSync`, `connectionsSyncAll`, `onConnectionsChanged`. |
| Documentation | `docs/connecteurs.md` : états d’une connexion, `marketLive`, règle « aucun nom de courtier dans les écrans », formulaire par courtier. |

Types rendus par Rust, sérialisés en camelCase :

| Type | Champs |
|---|---|
| `ConnectionsView` | `connections: Vec<ConnectionView>`, `marketLive: bool`, `toReview: usize` |
| `ConnectionView` (étendu) | champs actuels, plus `status`, `accounts` (libellés des comptes rattachés, « PEA », « CTO », « Crypto »), `value: Option<f64>` (absent en mode discret) et `valueIsClose: bool` |
| `CatalogueEntryView` | `code`, `name`, `country`, `colour`, `capabilities`, `available` (faux s’il a déjà une connexion configurée, D8) |

## 3. Base de données

Pas de migration. `SCHEMA_VERSION` reste à 9.

Une seule nouvelle lecture : la recherche locale dans `instruments`, par nom, ISIN ou symbole, insensible à la casse et aux accents comme le reste de Vigie (voir comment la palette compare aujourd’hui), limitée à 20 résultats, titres détenus d’abord.

## 4. Sources de données

Aucun appel nouveau, à aucun service. La recherche locale ne lit que la base. « Synchroniser maintenant » lance les lectures du cycle habituel de la synchronisation (`portfolio`, `transactions`), dans la même file que les autres demandes. Une demande qui arrive pendant une synchronisation en cours est fusionnée avec elle, pas mise en attente une seconde fois.

## 5. Écran et comportement

Les textes entre guillemets sont à reprendre tels quels. Vigie tutoie, comme ailleurs.

### 5.1 Démarrage

- `main.ts` ne crée plus `createLoginView`. Il lit `connectionsList` avant de choisir la vue de départ (D7).
- La garde du clavier `.ecran-connexion:not([hidden])` disparaît. Les raccourcis à une lettre (D, L, S, F, I…) ne doivent pas se déclencher pendant la saisie dans le formulaire de connexion : vérifier la règle actuelle sur `input, select, textarea` pour chacun.
- Une session enregistrée se reprend comme aujourd’hui, en arrière-plan. Pendant ce temps, l’état est `CONNECTING` et les vues s’affichent déjà.

### 5.2 Vue Connexions

De haut en bas :

1. **Titre** « Connexions », puis : « Vigie démarre même si une connexion est coupée : les chiffres de ce courtier restent ceux de sa dernière synchronisation, datés. » À droite, le bouton « Tout synchroniser », inactif si aucune connexion n’est connectée.
2. **Une carte par connexion configurée**, dans l’ordre de `connections_list` :
   - pastille aux initiales, dans la couleur de la connexion ;
   - nom (libellé de la connexion) et comptes rattachés : « PEA · CTO · Crypto » ;
   - deux étiquettes : type d’accès (« Accès non officiel », « API officielle », « Import de relevé », « Saisie manuelle ») et familles (« Comptant », « Levier ») ;
   - valeur de la connexion, masquée en mode discret comme tout montant, avec « cours de clôture » si `valueIsClose` ;
   - état (D3), en couleur : vert pour `UP_TO_DATE`, ambre pour `CONNECTING` et `ACTION_NEEDED`, rouge pour `FAILING`, gris pour `DISCONNECTED` ;
   - bouton principal selon l’état : « Se connecter » si `DISCONNECTED`, « Saisir le code » ou rien si `ACTION_NEEDED`, rien sinon ;
   - menu « ••• » : « Synchroniser maintenant » (si connectée), « Ce que donne cette connexion », « Se déconnecter et oublier mes identifiants » (avec confirmation : « Vigie garde tes données, mais ne les mettra plus à jour. »).
3. **Le panneau de connexion.** Il s’ouvre à droite de la carte, ou dessous en fenêtre étroite, quand on clique « Se connecter », « Saisir le code » ou un courtier de la liste d’ajout. Pour Trade Republic, c’est le formulaire actuel avec ses étapes, ses textes et ses codes d’erreur (`identifiants`, `attente`, `code`, `reessayer`). Seuls changent son contenant et son titre : « Connexion à Trade Republic », sans la devise. Sous le formulaire, en note : « Accès non officiel : Trade Republic ne documente pas cette interface, elle peut cesser de fonctionner à tout moment. Vigie ne passe aucun ordre. » Le panneau se ferme quand l’état devient `UP_TO_DATE`.
4. **« Ajouter un courtier »**, liste des entrées de `catalogue_list` dont `available` est vrai, groupées par type d’accès. Chaque ligne affiche le nom et les familles. S’il n’y en a aucune : « Vigie ne sait lire que ces courtiers pour l’instant. »
5. **« Ce que donne cette connexion »** : tableau des capacités de chaque connexion configurée. Lignes « Positions », « Opérations », « Cours en direct », « Liste de suivi », « Document fiscal ». La valeur est « oui » ou « non ». Sous le tableau : « Les écrans s’adaptent à ces capacités, jamais au nom du courtier. »

Une base sans connexion configurée n’a que les sections 1 et 4, plus le panneau si on en ouvre un.

Le formulaire de connexion déclenché par une reconnexion en arrière-plan (code demandé) n’apparaît plus de lui-même. L’indicateur passe à l’ambre (§ 5.3), et un clic dessus ouvre la vue Connexions avec le panneau déjà sur l’étape du code.

### 5.3 Barre du haut et ruban

- L’indicateur `.connexion` est **toujours visible**. Il résume :
  - une connexion configurée : « Trade Republic · à jour », « Trade Republic · reconnexion… », « Trade Republic · code demandé », « Trade Republic · déconnecté » ou « Trade Republic · ne répond plus » (le nom vient de la connexion, pas du code) ;
  - plusieurs : « 3 courtiers · à jour » ou « 3 courtiers · 1 à revoir » ;
  - aucune : « Aucun courtier ».
- Sa couleur suit le pire état. Une erreur récente d’un autre service (Yahoo, Binance, Claude…) le fait passer au rouge comme aujourd’hui, avec « · un service ne répond plus » à la suite.
- Un clic ouvre le panneau actuel (`panneau-etat`), complété en haut par une ligne par connexion (pastille, nom, état court) et un bouton « Gérer les connexions », qui ouvre la vue. Le bouton « Se déconnecter et oublier mes identifiants » quitte ce panneau pour le menu de la carte. Le journal des erreurs, la section « Version » et la section « Fenêtre » restent dans le panneau.
- Le ruban du plein écran montre le même résumé.
- La zone de notification (`tray.rs`) remplace « Hors ligne » par « Données du 15/12 à 18:02 » quand rien n’est connecté et qu’une date existe, sinon par « Aucun courtier ».

### 5.4 Ce qui demande la source de marché

Quand `marketLive` est faux :

| Fonction | Aujourd’hui sans connexion | Après |
|---|---|---|
| Recherche (Ctrl K) | Erreur `not connected` | Recherche locale parmi les titres connus de Vigie, avec en tête : « Recherche limitée aux titres déjà connus : Trade Republic n’est pas connecté. » Le nom vient de la connexion qui porte la source |
| Ajouter ou retirer un suivi | Erreur | Bouton inactif, info-bulle : « Demande une connexion à jour. » |
| Courbe du jour et mini-courbes | Erreur silencieuse ou réessais toutes les 10 s | Rien n’est demandé, la courbe reste vide. Les réessais attendent `connections-changed` |
| Fiche d’un titre jamais lu | Fiche vide | « Fiche pas encore lue : elle le sera à la prochaine connexion. » |
| Actualités, évènements, comparaison | Selon l’écran | Ce qui est en base, sans erreur |
| Alertes de cours | Ne se déclenchent pas, sans le dire | En tête du panneau des alertes : « Les alertes de cours attendent des cours en direct. » |

Aucune de ces situations n’écrit dans le journal des erreurs : une absence de connexion n’est pas une panne. `AppError::NotConnected` reste la réponse de Rust ; c’est l’écran qui ne la présente plus comme une erreur. Le lot 89 dresse la liste exacte. Ce tableau en est le point de départ, pas la limite.

## 6. Ce qui ne change pas

- Tous les chiffres : photographie identique (§ 0.3).
- La synchronisation, ses intervalles, ses appels et leur liste autorisée.
- La reprise de session, le délai de grâce des écarts de quantité, le contrôle des quantités.
- Les vues, sauf leur état vide et les phrases du § 5.4.
- La note « cours de clôture » de la barre du haut.
- Le schéma de la base (v9) et les identifiants.
- Rien sur la valeur nette, l’exposition ni le levier. Ils viendront avec IG, quand un compte à levier existera. Le total du haut reste le total actuel.

## 7. Vérifications dans `app/`

À chaque lot : `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` complet, photographie identique.

### 7.1 Tests Rust

- **État d’une connexion** : une table de cas couvre chaque combinaison de la session (cinq états), des identifiants (présents ou absents), des données (aucune ou présentes) et des erreurs (aucune, récente, ancienne, écart de quantité seul). Chaque cas donne le `ConnectionStatus` du § D3.
- **À revoir** : `toReview` compte exactement les états du § D3.
- **Valeur par connexion** : sur `base_v8.sql` migrée, la somme des valeurs des connexions égale le total de `portfolio_summary_at("ALL")`, au centime près. Avec la connexion fictive de PLAN-7 (`broker/fictif.rs`), chaque valeur ne compte que ses comptes comptants.
- **Catalogue** : `available` est faux pour Trade Republic quand `tr` est configurée, vrai sinon.
- **Recherche locale** : nom avec ou sans accent, ISIN, symbole d’une crypto, détenus d’abord, 20 au plus, aucune requête réseau.
- **Synchroniser** : `Request::Now` relit positions et opérations ; deux demandes rapprochées n’en font qu’une ; sans connexion, `connection_sync` répond `NotConnected` sans rien écrire au journal.
- **Événement** : `connections-changed` est émis à `mark_synced`, à un changement de statut de la session et à une erreur d’une source de courtier ; pas à une erreur de Yahoo.
- **Coffre d’essai** : avec `VIGIE_DATA_DIR`, le service du coffre est `mon-suivi-essai`. Sans, il reste `mon-suivi`. Ce test ne lit ni n’écrit le vrai coffre.

### 7.2 Recette d’écran

Sur la base de démonstration (lot 89), avec le coffre d’essai, en version de développement. Captures dans `app/docs/captures/etape8/`, sans aucune donnée réelle :

| Scénario | Attendu |
|---|---|
| Base vierge, aucun identifiant | Vigie ouvre Connexions ; « Ajouter un courtier » liste Trade Republic ; les autres vues montrent l’état vide ; indicateur « Aucun courtier » |
| Base de démonstration, aucun identifiant | Vigie ouvre la dernière vue ; chiffres de la photographie (cours de clôture) ; carte Trade Republic « Déconnecté · données du … » ; indicateur gris |
| Recherche sans connexion | Résultats locaux et la phrase du § 5.4 ; aucune erreur au journal |
| Formulaire hors réseau | Lancé avec `HTTPS_PROXY=http://127.0.0.1:9`, que `reqwest` suit : rien ne sort de la machine. Le message actuel « La connexion a échoué : … » s’affiche dans le panneau, et le reste de Vigie reste utilisable pendant tout le formulaire |
| Code demandé, confirmation, reconnexion | Avec `VIGIE_ESSAI_ETAT=code`, `attente` ou `reconnexion` : indicateur ambre, clic, panneau sur la bonne étape |
| Mode discret | Valeurs des cartes masquées |
| Fenêtre étroite | Panneau sous la carte ; indicateur réduit à sa pastille, titre complet en info-bulle |
| Thème clair et sombre | Couleur de Trade Republic lisible dans les deux |

L’essai réel, connecté au compte de l’utilisateur, lui revient au lot 95. L’exécutant ne se connecte jamais à un vrai compte.

### 7.3 Mesures

Sur le jeu de PLAN-5 § 7.2 (`bilan_mesures::fill`) : `connections_list` et la recherche locale, médiane et 95e centile dans `docs/mesures.md`. Plafonds : 20 ms pour `connections_list`, 50 ms pour la recherche locale. Les mesures du lot 88 ne doivent pas se dégrader de plus de 10 %.

## 8. Lots

### Lot 89 : État initial, coffre d’essai et base de démonstration

Relever versions, nombre de tests et temps de départ. Puis :

- **Coffre d’essai** (D10), avec son test. À faire en premier.
- **Base de démonstration** : test ignoré `ecrire_base_demo`. La commande pour l’ouvrir (`VIGIE_DEMO_DIR`, puis `VIGIE_DATA_DIR` avec `npm run tauri dev`) est écrite dans `a-valider.md`.
- **Inventaire**, dans `a-valider.md`, avec fichier et ligne :
  - chaque appel de `state.channel()` et `state.history_channel()`, et ce que l’écran fait de `NotConnected` ;
  - chaque lecture de l’événement `status` et de `authStatus` dans `src/` ;
  - chaque vue et chaque tuile qui s’affiche sur une base sans compte, avec ce qu’elle montre (capture).

**Terminé quand** la base de démonstration s’ouvre en développement sans toucher au vrai coffre (vérifié par le test et par l’absence de l’entrée `mon-suivi-essai` avant l’essai), et que l’inventaire complète le tableau du § 5.4.

### Lot 90 : État des connexions

`ConnectionStatus`, `ConnectionsView` (§ 2), identifiants présents suivis dans `AppState`, valeur par connexion, `catalogue_list`, événement `connections-changed`, `Request::Now`, `connection_sync` et `connections_sync_all`. Couleur du catalogue. Mise à jour de `docs/connecteurs.md`. L’écran n’appelle encore rien.

**Terminé quand** les tests du § 7.1, sauf la recherche locale, passent et que la photographie est identique.

### Lot 91 : Sources sans connexion

Recherche locale, et chaque ligne du tableau du § 5.4 complété au lot 89. La courbe du jour et les mini-courbes cessent leurs réessais et attendent `connections-changed`. Aucune erreur au journal pour une absence de connexion.

**Terminé quand** chaque ligne de l’inventaire a son comportement, vérifié sur la base de démonstration sans identifiant, et que le journal reste vide pendant cinq minutes d’usage.

### Lot 92 : Ouvrir sans écran de connexion

`loginView.ts` n’est plus créé au démarrage (le fichier reste jusqu’au lot 93, qui le déplace). Garde du clavier retirée. États vides (`etatVide.ts`) dans les vues du lot 89. Premier lancement (D7). Le formulaire est provisoirement ouvert par l’indicateur, dans le panneau d’état, pour qu’on puisse toujours se connecter entre ce lot et le suivant.

**Terminé quand** les deux premiers scénarios du § 7.2 sont conformes, et que le formulaire s’ouvre et affiche son erreur dans le scénario « Formulaire hors réseau ».

### Lot 93 : Écran Connexions

La vue du § 5.2 entière, son entrée dans la palette et `View`. Le formulaire passe dans `src/ui/connexions/tradeRepublic.ts`, sans changer ses étapes, ses textes ni ses codes d’erreur. `formulaires.ts` est la seule table qui associe un code du catalogue à un formulaire. Si un code n’a pas de formulaire, la ligne d’ajout est inactive : « Pas encore disponible ».

**Terminé quand** les scénarios du § 7.2 qui concernent la vue sont conformes, et qu’une recherche de « Trade Republic » et « TRADE_REPUBLIC » dans `connexionsView.ts`, `statusPanel.ts`, `etatVide.ts`, `main.ts` et l’entrée de la palette ne trouve rien (§ 0.5).

### Lot 94 : Barre du haut, ruban et zone de notification

Le § 5.3 entier. `statusPanel.ts` lit `connectionsList`, plus `authStatus`. La règle des 10 minutes y disparaît : elle est en Rust (D3). Le texte de la zone de notification est mis à jour et ses tests aussi.

**Terminé quand** tous les scénarios du § 7.2 sont conformes, captures à l’appui.

### Lot 95 : Livraison, cible 0.11.0

Recette complète du § 7 et mesures comparées au lot 89. Versions et fichiers de verrouillage à 0.11.0. Dans `NOUVEAUTES.md` :

> **Connexions**, nouvel écran : l’état de chaque connexion, la date de ses données et ce qu’elle sait faire. Vigie s’ouvre désormais même si Trade Republic n’est pas connecté : elle montre tes comptes tels qu’à la dernière synchronisation, avec les derniers cours de clôture. La recherche se limite alors aux titres déjà connus. La connexion à Trade Republic se fait depuis cet écran. Rien n’envoie quoi que ce soit à Trade Republic.

Pas de migration à signaler. Construire l’installeur. Le compte rendu liste ce qui est prêt pour l’étape de l’import de relevé.

**Terminé quand** la mise à niveau fictive 0.10.1 → 0.11.0 est vérifiée sur la base de démonstration. Laisser à l’utilisateur l’essai sur sa propre base, avec son vrai compte, et la décision de publier.

---

## 9. Critère de réussite de l’étape

Vigie 0.11.0 s’ouvre sans Trade Republic et montre les chiffres exacts de la 0.10.1, datés. Sans connexion, rien ne s’affiche comme une erreur. Trade Republic est une carte de l’écran Connexions, avec son état, sa date, sa valeur et ses capacités. L’écran lit ces informations dans Rust et ne nomme aucun courtier en dehors du formulaire de connexion.

L’étape suivante, l’import de relevé pour les courtiers au comptant sans API, peut alors ajouter une seconde carte sans toucher à la barre du haut ni à la logique de l’écran. Elle aura à traiter :
- les cours Yahoo d’un compte sans cours en direct, que `marketLive` prévoit déjà ;
- le retrait d’une connexion avec ses données (D9) ;
- une seconde connexion d’un même courtier (D8).
