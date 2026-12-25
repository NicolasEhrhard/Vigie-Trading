# Blocages et écarts

## Références

- pytr (https://github.com/pytr-org/pytr.git), copié dans `ref/pytr` le 2026-11-30 : commit `a2b7b99c9d39b4d8a72a13e880be4dc8deab6b59` du 2026-11-25.
- Dossier du projet, choisi par l'utilisateur le 2026-11-30 : `%USERPROFILE%\Documents\GitHub\TradingPasView`. Il remplace `C:\Perso\TradeApp` partout où le plan le cite.

## Blocages

### 2026-11-30 — Lot 1, vérification : versions Tauri différentes

- Commande : `npm run tauri dev`
- Message : `Found version mismatched Tauri packages. Make sure the NPM package and Rust crate versions are on the same major/minor releases: tauri (v2.13.0) : @tauri-apps/api (v2.12.5)`
- Solution : `Cargo.lock` verrouillé sur `tauri` 2.12.7 et `tauri-build` 2.7.6, conformes aux versions « 2.12 » et « 2.7 » du § 3.3. `Cargo.toml` est inchangé. Ne pas lancer `cargo update` sans revérifier avec `npx tauri info`.

### 2026-11-30 — Lot 2, étape 3 : dossier de la base de données

- Constat : le § 5 place la base dans `%APPDATA%\mon-suivi\` et cite `app.path().app_data_dir()`, qui renvoie `%APPDATA%\fr.perso.monsuivi\` à cause de l'identifiant du § 7.2.
- Décision de l'utilisateur : garder `%APPDATA%\mon-suivi\` (base et journal), obtenu avec `app.path().data_dir()` suivi de `mon-suivi`.

### 2026-11-30 — Lot 3, étape 2 : échec de la reprise au démarrage

- Constat : le § 4.1.4 dit « Échec = effacer les cookies » sans distinguer un refus d'une panne réseau.
- Choix : les cookies ne sont effacés que si Trade Republic refuse la session. Sans réponse du serveur, ou avec un code 429 ou 5xx, ils sont gardés et la reprise est retentée (1, 2, 5, 10 puis 30 secondes).

### 2026-11-30 — Lot 4, étape 1 : `instrumentSuitability` refusée

- Commande : `cargo run --bin tr_discovery`
- Message : `{"errors":[{"errorCode":"BAD_SUBSCRIPTION_TYPE","errorField":null,"errorMessage":"Unknown topic type: instrumentSuitability.31","meta":{"source":"MAPPER"}}]}`
- Effet : aucun sur l'éligibilité PEA, présente dans la fiche titre.
- Décision de l'utilisateur (validation de `tr-correspondances.md`) : ne plus envoyer cette demande.
- Même relevé : l'exemple « fr » est TotalEnergies (FR0000120271).

### 2026-11-30 — Lot 5, étape 4 : type d'opération `FREE_RECEIPT`

- Constat : l'export complet (depuis le 2019-01-01, accepté par le serveur) contient 2 lignes `FREE_RECEIPT` dans le PEA, absentes du relevé sur 90 jours : des titres reçus, avec une quantité et sans prix ni montant (2 réceptions de titres dans le PEA, en août et septembre 2026).
- Traitement actuel : règle du § 6.1 pour un type inconnu (`IGNORE` et ligne dans `app_errors`).
- Effet : ces titres ont ensuite été vendus ; sans cette entrée, les quantités calculées sont fausses et le produit de ces ventes compte entièrement comme un gain.
- Décision de l'utilisateur (arrêt du lot 8) : transfert ou apport, compté à la valeur du jour de réception (voir `remarques-lot8.md`).

### 2026-11-30 — Lot 5, étape 4 : `relationships/detailed` non appelée

- Le § 7.9 la cite pour les comptes ; les correspondances validées montrent que `accountPairs` suffit. Elle n'est pas appelée.

### 2026-11-30 — Lot 8 : « Mon prix de revient » sur un graphique en devise étrangère

- Constat : le prix de revient est en euros (prix Trade Republic), mais la bourse principale de plusieurs titres cote en dollars. Tracée telle que décrite au § 7.3, la ligne serait à un niveau faux.
- Choix : la ligne n'est tracée que si le graphique est en euros (`pru` absent sinon).
- Confirmé par l'utilisateur.

### 2026-11-30 — Lot 8 : pourcentages sur les longues périodes

- Constat : avec la formule du § 6.4, quand rien n'était détenu au début de la période (compte ouvert récemment), « Depuis le 1er janvier » et « Sur 1 an » affichent le même gain que « Depuis l'origine » avec un pourcentage bien plus fort (environ -58 % et -63 % contre -17 %), car les achats récents pèsent peu dans la base.
- Décision de l'utilisateur : une période où rien n'était détenu commence à la première opération.

### 2026-12-01 — Pourcentages des longues périodes comme Trade Republic

- Constat : les gains en euros concordent avec Trade Republic, mais pas les pourcentages. La formule du § 6.4 (Dietz modifiée) pèse chaque achat selon sa date ; avec des achats récents, la base est bien plus petite que l'argent versé, et le pourcentage plus fort.
- Décision de l'utilisateur : « Depuis le 1er janvier », « Sur 1 an » et « Depuis l'origine » affichent Gain / (`V(t0)` + achats − ventes − dividendes), soit Gain / (`V(t1)` − Gain). Base ≤ 0 : « — ». Cela modifie le § 6.4 pour ces trois périodes ; les trois autres et le Bilan par jour et par mois gardent la formule du plan.
- Formule déduite des chiffres affichés par Trade Republic le 2026-12-01 (« Depuis l'achat », écart d'au plus 0,16 point), et non d'une documentation.

### 2026-11-30 — Lot 8 : remettre « Volume » ou « Mes achats et ventes »

- Le § 7.3 donne une croix à chaque pastille, et le menu d'ajout ne cite pas ces deux éléments.
- Choix : le menu les propose lorsqu'ils ont été retirés.

### 2026-11-30 — Lot 10 : coupure réseau et journal des erreurs

- Constat : le § 7.6 passe l'indicateur au rouge après toute ligne dans `app_errors`, alors que l'essai du lot 10 attend orange puis vert autour d'une coupure.
- Choix : l'absence de réponse de Trade Republic (canal coupé, appel sans réponse, silence pendant la reconnexion) n'écrit pas dans `app_errors` ; elle s'affiche par « Reconnexion… » et figure dans le journal. Les refus et réponses inattendues restent enregistrés, comme toute erreur Yahoo, Binance ou OpenFIGI.
- Un état orange passe avant le rouge. Le panneau ouvert par l'indicateur contient aussi « Se déconnecter et oublier mes identifiants ».

### 2026-11-30 — Lot 11, étape 1 : constats sur la version construite

- Commande : `npm run tauri build`, puis lancement de `target/release/mon-suivi.exe`.
- Message : `Connecting to 'http://ipc.localhost/...' violates the following Content Security Policy directive: "default-src 'self'"` puis `IPC custom protocol failed, Tauri will now use the postMessage interface instead`.
- Effet : la règle de sécurité imposée au § 7.2 bloque le canal rapide entre l'écran et le cœur ; l'application fonctionne avec le canal de repli. Règle inchangée.
- Les deux installeurs contiennent aussi `tr_discovery.exe`, le programme de relevé du lot 4, déclaré par le `Cargo.toml` du § 3.3.

### 2026-11-30 — Après le lot 11 : nouveau nom et nouveau logo

- Demande de l'utilisateur : l'application s'appelle « Vigie », description « Elle veille, sans agir », avec un nouveau logo (src-tauri/icons/source.svg). Cela remplace le nom « Mon suivi » des § 7.2 et 7.3.
- Inchangés, pour garder les données et la connexion : identifiant `fr.perso.monsuivi`, dossier `%APPDATA%\mon-suivi`, entrées `mon-suivi` du Gestionnaire d'identification, exécutable `mon-suivi.exe`.
- Icônes regénérées avec `npx tauri icon`.

### 2026-11-30 — Lot 4, étape 2 : anonymisation élargie

- Constat : les règles du plan laissaient des données privées dans les réponses, dont des liens signés donnant accès aux documents du compte (`timelineDetailV2`).
- Ajouts au masquage : liens signés, curseurs de page, IBAN et adresses e-mail dans un texte, noms et valeurs personnelles répétés ailleurs, libellés des virements, paiements, cartes, cadeaux et parrainages, référence de paiement, jetons, et dans les réponses de compte les noms, l'adresse, le BIC, la nationalité et le numéro fiscal. Le numéro de compte espèces est numéroté comme les comptes titres.

### 2026-12-14 — Lot 47 : archivage des réponses Yahoo

- Constat : le PLAN-5 demande de garder les attentes dès leur réception, et aussi de ne pas étendre l'archivage sans autorisation (§ 4.1). Aucune autorisation n'est connue.
- Choix : le mécanisme est construit, désactivé par défaut. La saisie et l'import fonctionnent sans lui.

### 2026-12-18 — Étape 7, lot 81 : la photographie ne peut pas être un test d'intégration

- Constat : le plan place la photographie dans `src-tauri/tests/photographie/`. Un test d'intégration de `tests/` ne voit que l'interface publique du crate ; les fonctions internes qui servent les écrans sont `pub(crate)`.
- Choix : le test vit dans le crate (`src/photographie.rs`, `#[cfg(test)]`) et lit ses fichiers dans `tests/photographie/` (`include_str!` pour la base, chemin du manifeste pour les réponses attendues). Rien d'autre ne change.

### 2026-12-18 — Étape 7, lot 82 : pas de `REFERENCES` sur une colonne ajoutée avec un défaut

- Constat : le plan (§ 3) écrit `connection_id TEXT NOT NULL DEFAULT 'tr' REFERENCES connections(id)` par `ADD COLUMN`. SQLite refuse : « Cannot add a REFERENCES column with non-NULL default value » quand les clés étrangères sont actives, ce qui est le cas de la migration. Les désactiver dans la transaction est sans effet.
- Choix : `connection_id` est une colonne texte sans `REFERENCES` sur `accounts`, `transactions` et `broker_positions`. Reconstruire ces tables est exclu par D9. La reconstruction avec clé étrangère reste au plan d'IG, avec la procédure écrite du D9.

### 2026-12-18 — Étape 8, lot 89 : captures de l'inventaire reportées au lot 92

- Constat : le § 8 (lot 89) demande, pour chaque vue sur une base sans compte, « ce qu'elle montre (capture) ». Tant que `loginView.ts` recouvre l'application, aucune vue n'est visible sur une base sans identifiant.
- Choix : l'inventaire du lot 89 est fait par lecture du code (`a-valider.md`). Les captures sont prises au lot 92, qui retire l'écran de connexion, sur la base vierge.

### 2026-12-18 — Étape 9, avant le lot 97 : IG ne tient pas dans le schéma v9

- Constat : PLAN-9 § 3 et D4 disent « pas de migration ». Or `accounts.kind` a un `CHECK (kind IN ('PEA','CTO','CRYPTO'))` que `ALTER TABLE` ne peut pas changer (reconstruire `accounts` est exclu par la migration v9 : il casserait `transactions` et `broker_positions`). Un compte IG (CFD, spread betting) ne peut donc pas être écrit. De plus `broker_positions` ne garde qu'une quantité : ni sens (achat ou vente), ni niveau d'ouverture, ni marge, ni solde de compte, que le calcul d'un compte à levier demande (D5, D6). Enfin `instruments.isin` est la clé primaire : l'`epic` d'IG n'y a pas sa place sans détour.
- Choix : rien n'est codé. Proposition à valider par l'utilisateur : une migration v10 **purement additive** (nouvelles tables pour les comptes, positions, soldes et opérations à levier ; aucune table existante modifiée), ce qui garde les calculs au comptant et la photographie identiques par construction. PLAN-9 § 3, D4 et le lot 97 sont à réviser en ce sens.

### 2026-12-25 — Étape 14, lot 143 : une clôture peut manquer le jour du relevé

- Constat : le contrôle de D6 compare la valeur de part à la clôture du même jour. Yahoo n'avait pas de clôture le 18 décembre 2026 pour un ETF coté à Xetra, alors que les jours voisins y sont.
- Choix : ne pas comparer à un jour voisin, qui accepterait un autre titre au cours proche. Vigie essaie la place suivante, puis garde la valeur du relevé.
