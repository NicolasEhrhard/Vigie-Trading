# Plan de construction, étape 7 : fondations multi-courtiers

Plan du 18 décembre 2026. Point de départ vérifié dans le dépôt : branche `codex/etape-6`, `372e7f9` (compte rendu de l’essai de la 0.10.0), Vigie 0.10.0, SQLite v8. Ce plan prolonge [PLAN.md](PLAN.md) à [PLAN-6.md](PLAN-6.md). Le dernier lot numéroté est le 80.

Point de départ produit : étude « Vigie multi-courtiers » du 18 décembre 2026, avec ses maquettes. Elle conclut qu’il faut deux familles de comptes : **au comptant**, dont Trade Republic fait partie, et **à levier**, comme IG. Ces deux familles se rejoignent sur le sous-jacent et sur trois chiffres : valeur nette, exposition et levier. Elle demande aussi que le troisième courtier ne coûte rien de plus que le deuxième. Elle découpe le travail en six étapes. **Ce plan ne couvre que la première : des fondations invisibles.**

À la fin de cette étape, Vigie fait exactement ce qu’elle fait aujourd’hui, au chiffre et au pixel près. Mais :

- tout ce qui dépend de Trade Republic **en tant que courtier** passe par un connecteur déclaré, le premier d’un catalogue ;
- la base sait qu’un compte appartient à une connexion et à une famille ;
- la base sait qu’un titre peut avoir un code propre à chaque courtier, et qu’une opération a un sens comptable indépendant du vocabulaire de Trade Republic ;
- les calculs ne lisent plus aucun type d’opération propre à Trade Republic.

| Ordre | Chantier | Résultat vérifiable | Lots |
|---|---|---|---|
| 1 | Filet de sécurité | Jeu figé en SQL v8 couvrant chaque type d’opération TR ; photographie des vues comparée à chaque lot | 81 |
| 2 | Base v9 | Connexions, familles, alias de titres, sens des opérations, journal ouvert | 82 |
| 3 | Contrat de connecteur | Modèle normalisé, catalogue, capacités ; Trade Republic en est le premier connecteur | 83 et 84 |
| 4 | Synchronisation par connexion | Rôle de courtier et rôle de source de marché séparés | 85 |
| 5 | Calculs sans vocabulaire TR | Fiscalité, Bilan, Miroir et Claude lisent le sens normalisé | 86 |
| 6 | Garde-fous et livraison | Lecture seule testée, guide « ajouter un connecteur », version de test | 87 et 88 |

Rien ici ne parle encore à IG ni à un autre courtier. L’écran Connexions, l’import de relevé et IG sont les étapes suivantes de l’étude. Ils feront chacun l’objet d’un plan.

---

## 0. Règles pour l’exécutant

1. Reprendre les § 0 de PLAN-5 et PLAN-6 sans exception, ainsi que la confidentialité de PLAN-3 § 2 : un commit local par lot « Lot N : titre », suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`. Dépôt public, sans aucune donnée personnelle. Aucun envoi, tag ni publication. Ne pas modifier les plans antérieurs.
2. **Travaux locaux à préserver.** Au 18 décembre 2026, la copie de travail contient des modifications non validées :
   - `sync.rs` et `lib.rs` : délai de grâce des écarts de quantité, `GAP_GRACE_SECS` ;
   - `src/ui/statusPanel.ts` ;
   - `PLAN.md`.

   Les faire valider par l’utilisateur ou les mettre de côté **avant** le lot 81. La photographie de référence doit être prise sur un état connu. Branche proposée : `codex/etape-7`.
3. **Aucun changement visible.** Pas de nouveau texte, pas de nouvel écran, pas de chiffre différent, pas de nouvel appel réseau. La seule preuve admise est la comparaison exacte avec la photographie du lot 81 (§ 7.1). Si une différence apparaît, le lot n’est pas terminé, même si la nouvelle valeur semble « plus juste ». Une correction de calcul relève d’un autre plan.
4. Vigie reste en lecture seule vis-à-vis de tout courtier. Seule exception : la liste de suivi de Trade Republic, que Vigie modifie déjà (`addToWatchlist`, `removeFromWatchlist`). Elle reste permise et doit être nommée dans la liste autorisée du lot 87.
5. Les calculs restent en Rust, dans `domain/`, sans accès réseau. Aucune dépendance nouvelle sans motif écrit dans `a-valider.md`. En particulier, pas d’`async-trait` (décision D2).

## 1. Décisions de conception

- **D1 — Les deux rôles de Trade Republic.** Trade Republic est aujourd’hui à la fois un **courtier** et une **source de marché**.
  - Rôle de courtier : comptes, positions, opérations, quantités annoncées.
  - Rôle de source de marché : fiches, cours en direct, historique, actualités, recherche, détails des ETF, liste de suivi.

  Cette étape ne fait passer par le connecteur que le rôle de courtier. Le rôle de source reste dans `tr/` et dans les tables `tr_daily_close`, `tr_documents` et `instruments.tr_exchange` / `tr_symbol`, qui ne changent pas de nom. Quand Vigie fonctionnera sans Trade Republic, ce rôle sera repris par Yahoo et Binance. C’est un plan ultérieur.
- **D2 — Un contrat, sans objet dynamique.** Les connecteurs sont les variantes d’une énumération `Connector`. Ajouter un courtier, c’est ajouter :
  - une variante ;
  - un fichier `broker/<courtier>.rs` ;
  - une ligne au catalogue.

  Le compilateur signale alors chaque `match` à compléter. Les fonctions asynchrones restent de simples `async fn`. Chaque connecteur déclare ses **capacités** : type d’accès (`OfficialApi`, `Unofficial`, `FileImport`, `Manual`), familles, cours en direct, document fiscal, liste de suivi. Le reste de Vigie lit les capacités, jamais le nom du courtier.
- **D3 — Une connexion, des comptes.** Une connexion est une instance d’un courtier : un identifiant stable, un code du catalogue, un libellé, un environnement (`LIVE` ou `DEMO`) et la date des dernières données. La connexion existante reçoit l’identifiant `tr`. Les secrets déjà enregistrés s’appellent `tr.phone`, `tr.pin` et `tr.cookies.*` : ils suivent donc déjà la règle `<connexion>.<nom>`, qui devient obligatoire. Aucun secret n’est déplacé.
- **D4 — Pas de liste fermée de courtiers en SQL.** Le code du courtier et la source d’une erreur sont du texte, validé en Rust par le catalogue. Un nouveau courtier ne demande donc aucune migration. Les familles (`CASH`, `LEVERAGED`) et les sens d’opération gardent un `CHECK` : ils ont une portée comptable.
- **D5 — Identifiants existants inchangés.** Les numéros de compte TR, `CRYPTO` et les identifiants d’opération TR restent tels quels. Ils sont référencés partout, y compris dans les réglages et les cibles. Les comptes et opérations des connecteurs suivants auront des identifiants préfixés `<connexion>:`. Aucune clé primaire ne change.
- **D6 — Un sens comptable par opération.** La colonne `transactions.flow` dit ce que l’opération est pour Vigie, quel que soit le courtier. Le type brut est gardé pour l’audit, renommé `broker_type`. Les valeurs sont fixées au lot 82 à partir de `docs/tr-correspondances.md` et des usages actuels. **Deux types TR traités différemment aujourd’hui reçoivent deux valeurs différentes.**
  - Exemple : `TRANSFER_IN` compte comme un versement sur le PEA (`tax::PEA_DEPOSIT`), alors que `TRANSFER_INBOUND` ne compte pas. Ils ne peuvent pas partager la même valeur.
  - Valeurs de départ, à confirmer : `NONE` (achat, vente, dividende, déjà dans `kind`), `PEA_DEPOSIT`, `DEPOSIT`, `WITHDRAWAL`, `INTEREST`, `SHARES_IN` (ancien `FREE_RECEIPT`), `CARD`, `BONUS`, `OTHER`.
- **D7 — Les familles filtrent les calculs actuels.** Tous les calculs existants (prix de revient, Bilan, fiscalité, Miroir, frais, projection, cible) ne lisent que les comptes `CASH`. Aujourd’hui, c’est tout le monde. Demain, un compte à levier ne pourra pas y entrer par accident.
  - `tax::Account::from_kind` range aujourd’hui tout type inconnu dans la crypto (`_ => Account::Crypto`). Il doit refuser un type inconnu et l’écarter avec un motif.
- **D8 — Alias de titres.** `instrument_aliases(broker, code) → isin` relie le code d’un courtier à la fiche. C’est déjà un besoin pour Trade Republic : les cryptos arrivent par symbole, aujourd’hui rapprochées par `repo::crypto_isin_by_symbol`. La table est remplie à partir de `instruments.tr_symbol`.
  - La table `underlyings`, pour les sous-jacents sans ISIN, attend l’étape IG. Rien ne l’utiliserait ici.
- **D9 — Une modification du schéma qui attend.** Étendre `accounts.kind` à `CFD` et `TURBO` demande de reconstruire la table. Or les migrations tournent dans une transaction avec `foreign_keys=ON`, et `transactions` et `tr_positions` référencent `accounts`. Cette étape se limite donc à `ALTER TABLE … ADD COLUMN`, `RENAME COLUMN` et `RENAME TO`, sans reconstruction des tables liées.
  - La reconstruction est reportée au plan d’IG, avec une procédure écrite : désactiver les clés étrangères hors transaction, puis `foreign_key_check` avant validation.
  - `app_errors`, sans clé étrangère, peut être reconstruite dès maintenant, comme en v2, v3 et v7.

## 2. Fichiers et interfaces

Chemins relatifs à `app/src-tauri/src/`. « Nouveau » signale un fichier à créer. Adapter au dépôt au début de chaque lot.

| Zone | Travail |
|---|---|
| Contrat | Nouveaux :<br>• `broker/mod.rs` : `Connector`, `Capabilities`, `AccessKind`, `Family` ;<br>• `broker/model.rs` : types normalisés ci-dessous ;<br>• `broker/catalogue.rs` : un enregistrement par courtier (code, nom affiché, pays, type d’accès, familles, source d’erreur, couleur) ;<br>• `broker/trade_republic.rs`. |
| Base | Nouveau `db/migrate_v9.sql`, `SCHEMA_VERSION = 9` dans `db/mod.rs`. Requêtes : `db/repo.rs` et nouveau `db/connections.rs`. |
| Synchronisation | `sync.rs` découpé en :<br>• `sync/mod.rs` : planification et `PriceBoard` ;<br>• `sync/broker.rs` : comptes, positions, opérations et contrôle des quantités pour une connexion, à travers `Connector` ;<br>• `sync/market.rs` : fiches, détails des ETF, places, fondamentaux, clôtures, suivi des cours. |
| État | `state.rs` : un registre `Connections` qui tient une connexion vivante par identifiant. Il n’en contient qu’une à cette étape. `TrSession` reste dans la connexion `tr`. |
| Calculs | `domain/classify.rs` ne garde que `Kind`. La traduction des types TR passe dans `broker/trade_republic.rs`. Remplacer les lectures de `tr_type` par `flow` dans :<br>• `domain/tax.rs`, `domain/declaration.rs` ;<br>• `views/bilan.rs`, `bilan_mesures.rs`, `fiche.rs`, `fiscalite.rs`, `miroir.rs`, `briefing.rs` ;<br>• `ai/context.rs`, `ai/tools.rs` ;<br>• `db/repo.rs`. |
| Commandes | Nouvelle commande `connections_list()` en lecture seule, déclarée dans `lib.rs`, non appelée par l’écran à cette étape. Elle sert aux tests et à l’écran Connexions de l’étape suivante. |
| Documentation | Nouveau `docs/connecteurs.md` : le contrat, les capacités, la règle des secrets, la liste autorisée des appels, et les étapes pour ajouter un courtier. |

Types normalisés (`broker/model.rs`), tous en euros sauf mention :

| Type | Champs |
|---|---|
| `BrokerAccount` | identifiant chez le courtier, type (`PEA`, `CTO`, `CRYPTO`), famille, devise, libellé |
| `InstrumentRef` | ISIN s’il est connu, code chez le courtier, nom, nature |
| `BrokerPosition` | compte, `InstrumentRef`, quantité annoncée |
| `BrokerOperation` | identifiant, compte, instant UTC, `Kind`, `flow`, type brut, `InstrumentRef` éventuel, quantité, prix, montant, frais, impôt, ligne brute |

Contrat du connecteur :

| Fonction | Rend |
|---|---|
| `capabilities()` | ce que le connecteur sait faire |
| `accounts()` | `Vec<BrokerAccount>` |
| `positions(account)` | `Vec<BrokerPosition>` |
| `operations(since)` | `Vec<BrokerOperation>`, avec un chevauchement géré par le connecteur |

Aucune fonction du contrat n’écrit en base. C’est `sync/broker.rs` qui écrit, dans une transaction par connexion.

## 3. Base de données : version 9

État vérifié : `SCHEMA_VERSION = 8`, migrations dans une seule transaction, `foreign_keys=ON` (`db/mod.rs`). Ajouter `migrate_v9.sql` à la suite, y compris pour une installation neuve.

| Objet | Changement |
|---|---|
| `connections` (nouveau) | PK texte `id`, `broker` (code du catalogue), `label`, `environment` `LIVE`/`DEMO`, `colour` (nullable), `created_at`, `last_sync_at`, `data_as_of` (nullables). Une ligne insérée : `('tr', 'TRADE_REPUBLIC', 'Trade Republic', 'LIVE', …)`. |
| `accounts` | `ADD COLUMN` :<br>• `connection_id TEXT NOT NULL DEFAULT 'tr' REFERENCES connections(id)` ;<br>• `external_id TEXT` (rempli avec `id`) ;<br>• `family TEXT NOT NULL DEFAULT 'CASH' CHECK (family IN ('CASH','LEVERAGED'))` ;<br>• `currency TEXT NOT NULL DEFAULT 'EUR'`.<br>Le `CHECK` de `kind` ne change pas (D9). |
| `transactions` | `RENAME COLUMN tr_type TO broker_type`. `ADD COLUMN flow TEXT NOT NULL DEFAULT 'NONE' CHECK (flow IN (…))`, rempli par un `UPDATE … CASE broker_type …` qui reprend exactement le traitement actuel de chaque type (D6). `ADD COLUMN connection_id TEXT NOT NULL DEFAULT 'tr'`. |
| `tr_positions` | `RENAME TO broker_positions`. Ajouter `connection_id TEXT NOT NULL DEFAULT 'tr'`. |
| `instrument_aliases` (nouveau) | PK (`broker`, `code`), `isin` non nul. Rempli avec `('TRADE_REPUBLIC', tr_symbol, isin)` pour les cryptos dont `tr_symbol` est connu. |
| `app_errors` | Reconstruite sans `CHECK` sur `source`. Les sources sont validées en Rust : catalogue des courtiers, plus `YAHOO`, `BINANCE`, `OPENFIGI`, `APP`, `ANTHROPIC`, `GOOGLE_NEWS`, `TREASURY` et `ECB`. Les lignes sont copiées à l’identique. |

Tests :

- migration de v0 à v8 vers v9 ;
- seconde ouverture identique ;
- rollback complet si l’`UPDATE` de `flow` rencontre une valeur hors liste ;
- refus d’une base v10 ;
- `PRAGMA foreign_key_check` vide après migration ;
- chaque `broker_type` présent dans `docs/tr-samples/export.csv`, dans `timelineTransactions.json` et dans `tr-correspondances.md` reçoit un `flow` sans passer par `OTHER`, sauf ceux que `classify` ignore déjà.

## 4. Sources de données

Aucune nouvelle source, aucun nouvel appel. Les échantillons de `docs/tr-samples/` (`accountPairs.json`, `compactPortfolioByType-*.json`, `export.csv`, `timelineTransactions.json`) servent de jeu d’essai au connecteur Trade Republic. Les tests ne demandent ni réseau ni compte.

## 5. Comportement

Aucun comportement visible ne change (§ 0.3). Changements internes attendus :

- Après chaque synchronisation, `connections.last_sync_at` et `data_as_of` sont mis à jour. Rien ne les affiche encore.
- Le contrôle des quantités compare le calcul de Vigie aux quantités annoncées par la connexion, dans `broker_positions`. Il garde son délai de grâce et ses messages actuels. Le nom affiché vient du catalogue, « Trade Republic », donc le texte ne change pas.
- Une opération dont le type est inconnu suit le même chemin qu’aujourd’hui : `Kind::Ignore`, un `flow` `OTHER`, et un signalement.

## 6. Ce qui ne change pas

- L’écran, les textes, l’écran de connexion à Trade Republic, le mode discret, les tuiles et les raccourcis.
- Tous les chiffres : valorisation, PRU, TRI, fiscalité, déclaration, Miroir, frais, projection, cible, simulateur, alertes.
- Le rôle de source de marché de Trade Republic et ses tables (D1).
- Les secrets, leur emplacement et leur nom.
- Rien de spécifique à IG, à l’import de relevé ou à un autre courtier. Pas de `underlyings`, pas de compte `CFD`.

## 7. Vérifications dans `app/`

Reprendre le § 7 de PLAN-6 :

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`
- `npx tsc --noEmit`
- `npm run build`
- `scripts/simulation.test.mjs`
- `npm run tauri build` pour la livraison.

### 7.1 Photographie de référence

Le filet de sécurité de toute l’étape. Il doit couvrir précisément ce que l’étape modifie : les types d’opérations de Trade Republic, les comptes et les régimes fiscaux. Le jeu de PLAN-5 § 7.2 (`views/bilan_mesures.rs`, fonction `fill`) ne convient pas : un seul compte CTO, aucun versement, aucun intérêt, aucune crypto. De plus, il est rempli par `repo`, donc par le code même que l’étape modifie. Il reste réservé aux mesures du § 7.2.

**a) Un jeu d’entrée figé.** Nouveau fichier `src-tauri/tests/photographie/base_v8.sql` : un script SQL brut qui crée une base v8 complète, données comprises, et se termine par `PRAGMA user_version = 8;`.

- **Le schéma.** Il est relevé une fois au lot 81 : ouvrir une base vierge avec le code de la 0.10.0, puis recopier `sqlite_master`. Ensuite, le fichier est statique et validé.
- **Les données.** Elles sont écrites à la main, en `INSERT`. Jamais par `repo` ni par `fill`.
- **Les règles.** Uniquement des données fictives : ISIN `XX…`, numéros de compte inventés. Une date « aujourd’hui » fixe, le 15 décembre 2026. Trois années civiles d’opérations, 2024 à 2026.

Contenu minimal obligatoire :

| Données | Ce qu’elles vérifient |
|---|---|
| Un PEA, un CTO et `CRYPTO` | Les trois régimes et les périmètres |
| Achats, ventes partielles et totales, avec plus- et moins-values, sur le PEA et le CTO | PRU, gains réalisés, report des pertes du CTO |
| Dividendes sur le PEA et le CTO, avec impôt retenu | Lignes « Dividendes du PEA » et « Dividendes du CTO » |
| `TRANSFER_IN` sur le PEA, et aussi `TRANSFER_INBOUND`, `TRANSFER_INSTANT_INBOUND`, `TRANSFER_OUT` | Versements du PEA (`tax::PEA_DEPOSIT`), et la distinction de D6 |
| `INTEREST_PAYMENT` | « Intérêts des espèces », outil `INTEREST` de Claude |
| `FREE_RECEIPT` | Titres reçus sans paiement, comptés à la clôture du jour |
| `CARD_TRANSACTION`, `GIFT`, `REFERRAL` et un type inventé | `Ignore` et signalement |
| Cryptos : cessions sous 305 € une année, au-dessus l’année suivante | Seuil d’exonération |
| `tr_positions` avec un écart de quantité sur une ligne | Contrôle des quantités |
| Un ETF avec frais connus et composition (`fund_snapshots`), une action américaine | Frais, répartition ventilée, effet du dollar |
| `tr_daily_close` et `candles` sur toute la période | Bilan, TRI, courbes, référence passive, Miroir |
| Une cible de répartition | Cible |

Chaque type d’opération de `docs/tr-correspondances.md` y figure au moins une fois, sauf ceux que le code ignore sans les distinguer. Les cours en direct viennent d’un `PriceBoard` rempli dans le test, toujours avec les mêmes valeurs.

**b) La liste exacte de ce qui est photographié.** Pour chaque périmètre accepté (`ALL`, `PEA`, `CTO`, `CRYPTO`) :

| Zone | Fonctions |
|---|---|
| Marchés | `portfolio_summary`, `position_detail` (un titre par compte), `day_curve`, `watchlist_get` (`commands.rs`) |
| Bilan | `bilan_get` pour 2025 et 2026, `benchmark_curve`, `stress_positions` et `exposure_get`, `dollar_effect` |
| Fiscalité | `fiscalite::compute` et l’écran de `tax_year` pour 2024, 2025 et 2026, avec la déclaration (`declared`) |
| Miroir | `mirror_get`, `mirror_compare` |
| Frais, projection, cible | `fees_projection` (10 et 30 ans), `projection_run` (un plan fixe), `past_rates`, `allocation_target` sur les quatre axes |
| Tableau de bord | `briefing::read` |
| Fiche | La position et l’historique d’une action, d’un ETF et d’une crypto (`sheet_position`, `history_lines` sur `read_stored`), sans réseau |
| Claude | `ai::context::instrument_context`, `brief_context`, et l’outil des opérations de `ai::tools` avec `ALL`, `BUY`, `SELL`, `DIVIDEND` et `INTEREST` |
| Synchronisation | Messages de `quantity_gaps` à une heure fixe |

**Extraction préalable.** Certaines de ces commandes prennent `State<'_, AppState>`, ou lisent l’heure par `Utc::now()` ou `today()`. Chacune est d’abord coupée en deux :
- la commande Tauri, qui lit l’état et l’heure ;
- une fonction `pub(crate)` qui reçoit `&Db`, `&PriceBoard`, `today` et `now`.

C’est un pur déplacement de code. Le diff est relu : aucune ligne de calcul ne change. La photographie n’appelle que ces fonctions internes. Si une fonction a besoin du réseau, par exemple à travers `Market`, on photographie la partie locale et on le note dans `a-valider.md`.

**c) La comparaison.**
- **Enregistrement.** Chaque réponse est enregistrée en JSON, clés triées, une par fichier, dans `tests/photographie/attendu/`.
- **Le test.** Il copie `base_v8.sql` dans une base temporaire, l’ouvre avec `Db::open`, qui la migre à la version courante, appelle la liste b) et compare à l’octet près.
- **En cas d’écart.** Le test échoue en nommant le fichier et les premières lignes qui diffèrent.
- **Si une différence est voulue.** Ce ne peut être qu’un horodatage ou un ordre non significatif. Elle est justifiée dans `a-valider.md`, et la photographie est régénérée dans un commit séparé, jamais dans celui du lot.

**d) La preuve que le filet attrape.** Au lot 81, essayer trois erreurs volontaires. Chacune doit faire échouer le test, puis être annulée :
1. retirer le `TRANSFER_IN` du PEA dans `base_v8.sql` ;
2. faire compter `TRANSFER_INBOUND` comme un versement du PEA dans `domain/tax.rs` ;
3. changer la valeur de `tax::INTEREST`.

| Cas | Attendu observable |
|---|---|
| `base_v8.sql` migrée en v9 | Photographie identique, `foreign_key_check` vide |
| Installation vierge | Base v9 avec la connexion `tr` seule |
| Échantillons TR rejoués à travers le connecteur | Mêmes lignes de `transactions` qu’avant le lot 84, colonne `flow` en plus |
| Type d’opération inconnu | Ignoré et signalé comme aujourd’hui |
| Type de compte inconnu passé à `Account::from_kind` (test unitaire : le `CHECK` de la base l’interdit) | Écarté des calculs avec un motif, jamais compté en crypto |
| Sans Internet, sans Claude | Vigie démarre et affiche ce qu’elle a, comme en 0.10.0 |
| Connexion, déconnexion, reprise de session | Mêmes états et mêmes événements qu’en 0.10.0 |

### 7.2 Mesures

Sur le jeu de PLAN-5 § 7.2 (`bilan_mesures::fill`), pas sur `base_v8.sql` : temps de migration v8 → v9, synchronisation complète rejouée depuis les échantillons, première lecture du Bilan et de la fiscalité. Comparer au lot 81 : écart toléré de 10 %. Noter médiane et 95e centile dans `docs/mesures.md`.

---

## 8. Lots

### Lot 81 : État initial et photographie

Relever versions, tests et temps de départ. Lister dans `a-valider.md` chaque lecture de `tr_type`, `tr_positions` et `Account::from_kind`, avec son fichier et sa ligne. Puis, dans cet ordre :
1. écrire `base_v8.sql` (§ 7.1 a) ;
2. extraire les fonctions internes, sans changer aucun calcul (§ 7.1 b) ;
3. écrire le test et enregistrer la référence (§ 7.1 c) ;
4. faire la preuve (§ 7.1 d).

**Terminé quand** :
- chaque ligne du tableau du § 7.1 a est couverte par `base_v8.sql` ;
- la photographie est rejouée deux fois de suite à l’identique, sans réseau ;
- les trois erreurs volontaires du § 7.1 d font chacune échouer le test, et `a-valider.md` le note ;
- le diff de l’extraction ne contient que des déplacements de code et des paramètres ;
- `cargo test` et `cargo clippy --all-targets -- -D warnings` passent.

### Lot 82 : Migration v9

Écrire `migrate_v9.sql` (§ 3). Fixer la table des valeurs de `flow` d’après `tr-correspondances.md` et les usages du lot 81. La recopier dans `docs/connecteurs.md`. Adapter le SQL de `db/repo.rs` aux noms `broker_type` et `broker_positions`, sans rien changer d’autre.

**Terminé quand** les tests de migration du § 3 passent et que la photographie est identique.

### Lot 83 : Contrat et catalogue

Créer `broker/mod.rs`, `model.rs` et `catalogue.rs`. Écrire la règle des secrets `<connexion>.<nom>` et la vérifier sur les clés existantes. Créer `db/connections.rs` et la commande `connections_list()`.

**Terminé quand** le catalogue contient Trade Republic seul, avec ses capacités, et qu’un test vérifie :
- que chaque code de courtier est unique ;
- que chaque source d’erreur est connue ;
- que `connections_list()` rend la connexion `tr`.

### Lot 84 : Connecteur Trade Republic

Créer `broker/trade_republic.rs`. Il enveloppe `tr::topics::account_pairs`, `compact_portfolio_by_type`, `tr::export::download` et `parse_csv`. Il traduit les types TR en `Kind` et `flow`, ce qui est aujourd’hui le rôle de `classify`, et rend les types normalisés. Le rapprochement des cryptos passe par `instrument_aliases`.

**Terminé quand** les échantillons du dépôt rejoués à travers le connecteur produisent exactement les mêmes lignes qu’avant, et que `domain/classify.rs` ne connaît plus aucun type TR.

### Lot 85 : Synchronisation par connexion

Découper `sync.rs` en `sync/broker.rs`, `sync/market.rs` et `sync/mod.rs` (§ 2). Remplacer dans `sync/broker.rs` les appels directs à `tr::` par le `Connector` de la connexion. Ajouter le registre `Connections` à `state.rs`, sans changer `follow_connection`, le canal ni la reprise de session. Reprendre tel quel le délai de grâce des écarts, avec ses tests.

**Terminé quand** :
- les tests de `sync.rs` passent à leur nouvel emplacement ;
- la photographie est identique ;
- une synchronisation rejouée renseigne `connections.last_sync_at` ;
- aucun fichier de `sync/broker.rs` n’importe `crate::tr`.

### Lot 86 : Calculs sans vocabulaire TR

Remplacer chaque lecture de `tr_type` par `flow`, dans les fichiers du § 2 :
- `tax::INTEREST` et `tax::PEA_DEPOSIT` deviennent des valeurs de `flow` ;
- l’outil de Claude `INTEREST` lit `flow = 'INTEREST'`.

Filtrer toutes les requêtes de calcul sur `family = 'CASH'`. Rendre `Account::from_kind` exhaustif (D7).

**Terminé quand** :
- une recherche de `tr_type`, `broker_type` et des chaînes de types TR hors de `broker/trade_republic.rs`, `tr/` et des tests ne rend plus rien, sauf l’affichage brut de l’audit s’il existe ;
- la photographie est identique.

### Lot 87 : Garde-fous

Ajouter des tests de lecture seule :
- les topics WebSocket et chemins HTTP utilisés par `tr/` sont comparés à une liste autorisée écrite dans `docs/connecteurs.md`, y compris les deux écritures de la liste de suivi (§ 0.4) ;
- tout nouveau topic ou chemin fait échouer le test tant qu’il n’est pas ajouté et justifié.

Compléter `docs/connecteurs.md` avec les étapes pour ajouter un courtier :
1. une variante ;
2. un fichier ;
3. une ligne au catalogue ;
4. une liste autorisée ;
5. les échantillons ;
6. les tests de photographie.

**Terminé quand** un connecteur factice de test, `broker/fictif.rs` compilé seulement en test, peut être déclaré et synchronisé sans toucher à `sync/`, `domain/` ni `views/`.

### Lot 88 : Livraison de test, cible 0.10.1

Faire la recette complète du § 7 et comparer les mesures au lot 81. Mettre à jour les versions et les fichiers de verrouillage. Dans `NOUVEAUTES.md`, écrire : « Préparation interne à plusieurs courtiers, sans changement visible. » Construire l’installeur.

**Terminé quand** la mise à niveau fictive 0.10.0 → 0.10.1 est vérifiée et que le compte rendu liste ce qui est prêt pour l’étape suivante. Laisser à l’utilisateur l’essai sur sa propre base et la décision de publier.

---

## 9. Critère de réussite de l’étape

Sur le jeu fictif comme sur la base de l’utilisateur, Vigie 0.10.1 montre exactement ce que montrait la 0.10.0. Pourtant :

- son code de courtier ne connaît plus Trade Republic qu’à travers un connecteur ;
- sa base range chaque compte dans une connexion et une famille ;
- ses calculs ne lisent plus un seul type d’opération de Trade Republic ;
- un connecteur factice s’ajoute sans toucher aux calculs ni aux écrans.

L’étape suivante, l’écran Connexions et le démarrage sans Trade Republic, peut alors commencer sans rien défaire.
