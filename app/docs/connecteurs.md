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

