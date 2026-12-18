# Connecteurs de courtiers

Document de l'étape 7 (PLAN-7). Il grandit avec les lots : le lot 82 fixe les valeurs de `flow`, le lot 83 le contrat et le catalogue, le lot 87 la liste autorisée des appels et les étapes pour ajouter un courtier.

## Le sens comptable d'une opération : `transactions.flow`

Le type brut du courtier est gardé pour l'audit (`transactions.broker_type`, ancien `tr_type`). `flow` dit ce que l'opération est pour Vigie, quel que soit le vocabulaire du courtier. Les calculs lisent `kind` (ce qui s'échange : achat, vente, dividende) et `flow` (le reste), jamais le type brut.

Règle : **deux types traités différemment par un calcul ne partagent jamais une valeur.** `TRANSFER_IN` compte comme un versement du PEA ; `TRANSFER_INBOUND` ne compte pas : ils ont deux valeurs.

| `flow` | Sens | Types Trade Republic | Lu par |
|---|---|---|---|
| `NONE` | Achat, vente ou dividende : déjà dit par `kind` | `BUY`, `SELL`, `DIVIDEND` | — |
| `PEA_DEPOSIT` | Espèces qui arrivent sur le PEA et comptent dans ses versements | `TRANSFER_IN` | plafond et versements du PEA (`tax`) |
| `DEPOSIT` | Espèces reçues d'une banque | `TRANSFER_INBOUND`, `TRANSFER_INSTANT_INBOUND` | rien aujourd'hui |
| `WITHDRAWAL` | Espèces qui sortent | `TRANSFER_OUT` | rien aujourd'hui |
| `INTEREST` | Intérêts des espèces | `INTEREST_PAYMENT` | fiscalité (« Intérêts des espèces »), frais, outil `INTEREST` de Claude |
| `SHARES_IN` | Titres reçus sans paiement, comptés à la clôture du jour | `FREE_RECEIPT` | prix de revient, historique, fiscalité |
| `CARD` | Paiement par carte | `CARD_TRANSACTION` | rien aujourd'hui |
| `BONUS` | Cadeau ou parrainage | `GIFT`, `REFERRAL` | rien aujourd'hui |
| `OTHER` | Type jamais vu : traité comme `Ignore` et signalé | tout autre type | — |

Les valeurs sont fixées par `db/migrate_v9.sql` pour les lignes déjà en base, et par `domain/classify.rs` (`flow_of`) pour les lignes écrites ensuite. Un test (`every_type_seen_gets_the_flow_the_code_gives_it`) compare les deux sur chaque type des échantillons du dépôt et de `tr-correspondances.md`.

`kind` garde son `CHECK` (`BUY`, `SELL`, `DIVIDEND`, `IGNORE`) ; `flow` aussi. Le code du courtier et la source d'une erreur sont du texte, validé en Rust : un nouveau courtier ne demande aucune migration.

## Le contrat et le catalogue (lot 83)

Un courtier est une variante de l'énumération `Connector` (`broker/mod.rs`) : pas d'objet dynamique, pas d'`async-trait` (PLAN-7 D2). Le reste de Vigie lit ses **capacités**, jamais son nom.

| Capacité | Sens |
|---|---|
| `access` | `OFFICIAL_API`, `UNOFFICIAL`, `FILE_IMPORT` ou `MANUAL` : comment Vigie atteint les données |
| `families` | `CASH` (au comptant) et/ou `LEVERAGED` (à levier) |
| `livePrices` | cours en direct pour ce qu'il détient |
| `taxDocument` | un relevé fiscal que Vigie sait lire |
| `watchlist` | une liste de suivi que Vigie affiche |

Chaque courtier a une ligne dans `broker/catalogue.rs` : code (jamais modifié, c'est ce que `connections.broker` garde), nom affiché, pays, type d'accès, familles, source d'erreur, couleur. Le catalogue d'aujourd'hui :

| Code | Nom | Accès | Familles | Cours en direct | Document fiscal | Liste de suivi |
|---|---|---|---|---|---|---|
| `TRADE_REPUBLIC` | Trade Republic | `UNOFFICIAL` | `CASH` | oui | non | oui |

Les types normalisés rendus par un connecteur sont dans `broker/model.rs` : `BrokerAccount`, `InstrumentRef`, `BrokerPosition`, `BrokerOperation` (avec son `Kind` et son `Flow`). Les fonctions du contrat n'écrivent jamais en base : c'est la synchronisation qui écrit, dans une transaction par connexion.

### Les secrets : `<connexion>.<nom>`

Tout ce qu'une connexion garde dans le coffre porte le nom `<identifiant de la connexion>.<nom>` (`broker::secret_key`, `broker::secret_owner`). Les secrets de Trade Republic le suivaient déjà : `tr.phone`, `tr.pin`, `tr.cookies.count`, `tr.cookies.0`, `tr.cookies.1`… Aucun n'est déplacé. La clé de Claude, `anthropic.api_key`, suit la même forme mais n'appartient à aucune connexion. Un test vérifie ces noms.

### Les sources d'erreur

`app_errors.source` n'a plus de liste en SQL. `ErrorLog::record_error` la contrôle avec `catalogue::error_source_known` : les sources des courtiers du catalogue, plus `YAHOO`, `BINANCE`, `OPENFIGI`, `APP`, `ANTHROPIC`, `GOOGLE_NEWS`, `TREASURY` et `ECB`. Une source inconnue n'est jamais perdue : elle est écrite sous `APP`, sujet « source inconnue », avec son nom dans le message.

### Lire les connexions

`connections_list()` (`views/connexions.rs`) rend les connexions avec leurs capacités, en lecture seule. L'écran ne l'appelle pas encore.

## Le connecteur de Trade Republic (lot 84)

`broker/trade_republic.rs`. `Access::TradeRepublic` porte les deux liens ouverts pendant que le compte est connecté ; le reste de Vigie appelle le contrat (`accounts`, `positions`, `operations`) sans nommer le courtier.

| Contrat | Ce que fait Trade Republic |
|---|---|
| `accounts()` | `accountPairs` : un compte titres `TAX_WRAPPER` est le PEA ; un compte `DEFAULT` est le CTO et amène le compte `CRYPTO`. Un autre type est rendu dans `unknown`, jamais créé. |
| `positions(compte)` | `compactPortfolioByType` du compte titres. Les cryptos du portefeuille du CTO appartiennent au compte `CRYPTO`, et la lecture du CTO remplace aussi ce compte (`Holdings::covers`). Le compte `CRYPTO` n'a pas de lecture propre. |
| `operations(comptes, du, au)` | L'export officiel (`tr::export::download`), lu par `parse_csv`. |

Ce que le fichier de l'export dit d'un instrument : un symbole (`code`), qui est un ISIN pour un titre et un ticker pour une crypto, l'ISIN d'une crypto étant dans la description. Le rapprochement d'un ticker avec la fiche passe par `instrument_aliases` (courtier `TRADE_REPUBLIC`).

## La liste autorisée des appels à Trade Republic (lot 87)

Vigie ne fait que lire. Les seules écritures chez Trade Republic sont l'ajout et le retrait d'un titre de la liste de suivi (PLAN-7 § 0.4). Le test `tr/read_only.rs` lit `tr/` et compare ce qu'il envoie à cette table : **un topic ou un chemin nouveau fait échouer le test tant qu'il n'est pas ajouté ici avec sa raison**, et une ligne que plus rien n'utilise fait échouer le test aussi. Les trois seuls `POST` sont la connexion, son code et la demande d'export ; aucune méthode `PUT`, `DELETE` ni `PATCH` n'existe dans `tr/`.

Colonnes : type d'appel (`ws` : lien en temps réel ; `http` : interface web), valeur, accès (`lecture`, `écriture` ou `POST`), raison.

<!-- liste-autorisee:debut -->
| Type | Valeur | Accès | Raison |
|---|---|---|---|
| ws | `accountPairs` | lecture | les comptes titres et leur produit |
| ws | `compactPortfolioByType` | lecture | les positions d'un compte titres |
| ws | `instrument` | lecture | la fiche d'un instrument |
| ws | `stockDetails` | lecture | détails, agenda et analystes d'une action |
| ws | `etfDetails` | lecture | composition d'un fonds (pays, secteurs) |
| ws | `neonNews` | lecture | actualités d'un instrument |
| ws | `instrumentSuitability` | lecture | adéquation d'un instrument ; défini dans `tr/topics.rs`, sans appelant à ce jour |
| ws | `ticker` | lecture | cours en temps réel (abonnement) |
| ws | `neonSearch` | lecture | recherche d'un instrument |
| ws | `neonSearchTags` | lecture | étiquettes de la recherche ; défini, sans appelant à ce jour |
| ws | `watchlist` | lecture | la liste de suivi |
| ws | `addToWatchlist` | écriture | ajouter un titre à la liste de suivi, seule écriture avec la suivante |
| ws | `removeFromWatchlist` | écriture | retirer un titre de la liste de suivi |
| ws | `aggregateHistoryLight` | lecture | clôtures quotidiennes et cours du jour |
| ws | `timelineTransactions` | lecture | fil des opérations ; défini, sans appelant à ce jour |
| ws | `timelineDetailV2` | lecture | détail d'une ligne du fil ; défini, sans appelant à ce jour |
| http | `/api/v2/auth/account` | lecture | profil du compte, lu à la connexion et à la vérification de la session |
| http | `/api/v1/customer/relationships/detailed` | lecture | relations du client ; défini, sans appelant à ce jour |
| http | `/api/v1/portfolio-analytics/transactions/export/request` | POST | demande à Trade Republic de préparer le fichier des opérations |
| http | `/api/v1/portfolio-analytics/transactions/export/status` | lecture | avancement de la préparation |
| http | `/api/v1/portfolio-analytics/transactions/export/download` | lecture | téléchargement du fichier |
| http | `/api/v2/auth/web/login` | POST | ouvre la connexion |
| http | `/api/v1/auth/web/session` | lecture | reprise de la session |
| http | `/api/v2/auth/web/login/processes/{}` | lecture | état de la connexion en cours |
| http | `{}/authenticator-verification` | POST | envoie le code de l'application d'authentification, sous le chemin précédent |
<!-- liste-autorisee:fin -->

## Ajouter un courtier

Le courtier fictif `broker/fictif.rs` (compilé dans les tests seulement) est l'exemple : il est déclaré et synchronisé par `broker/fictif.rs` seul, sans toucher à `sync/`, `domain/` ni `views/`. Les étapes :

1. **Une variante** de `Connector` (`broker/mod.rs`) et de `Access`, avec ses trois cas (`of_broker`, `broker`, `capabilities`) et son cas de `Connector::open`. Le compilateur désigne chaque `match` à compléter.
2. **Un fichier** `broker/<courtier>.rs` : les trois lectures du contrat (`accounts`, `positions`, `operations`), qui rendent les types de `broker/model.rs` et traduisent le vocabulaire du courtier en `Kind` et en `Flow`. Rien ici n'écrit en base.
3. **Une ligne au catalogue** (`broker/catalogue.rs`) : code, nom, pays, accès, familles, source d'erreur, couleur. Si le courtier a une source d'erreur nouvelle, elle est celle de cette ligne : `app_errors` n'a pas de liste (D4).
4. **Une liste autorisée** : si le connecteur parle à une interface, ses appels sont écrits dans une table comme celle de Trade Republic et vérifiés par un test de lecture seule du même genre. Un accès par fichier n'en a pas.
5. **Les échantillons** : des réponses réelles anonymisées dans `docs/<courtier>-samples/`, que les tests du connecteur rejouent comme `docs/tr-samples/` ; l'identifiant de connexion (`<connexion>.<nom>` pour les secrets, D3) ; les identifiants de comptes sont préfixés par la connexion (`broker::account_id`).
6. **Les tests de photographie** : une base figée avec des comptes du courtier, dont un compte `LEVERAGED` s'il en a, et les écrans photographiés comme ceux du lot 81. Le résultat des écrans existants ne doit pas bouger.

