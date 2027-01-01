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
| `IG` | IG | `OFFICIAL_API` | `LEVERAGED` | non (cours à la minute) | non | non |
| `XTB` | XTB | `FILE_IMPORT` | `CASH` | non (cours différés) | non | oui, gardée par Vigie |
| `LINXEA` | Linxea | `FILE_IMPORT` | `INSURANCE` | non (clôtures) | non | non |
| `BOURSOBANK` | BoursoBank | `UNOFFICIAL` | `BANK` | non | non | non |

Les types normalisés rendus par un connecteur sont dans `broker/model.rs` : `BrokerAccount`, `InstrumentRef`, `BrokerPosition`, `BrokerOperation` (avec son `Kind` et son `Flow`). Les fonctions du contrat n'écrivent jamais en base : c'est la synchronisation qui écrit, dans une transaction par connexion.

### Les secrets : `<connexion>.<nom>`

Tout ce qu'une connexion garde dans le coffre porte le nom `<identifiant de la connexion>.<nom>` (`broker::secret_key`, `broker::secret_owner`). Les secrets de Trade Republic le suivaient déjà : `tr.phone`, `tr.pin`, `tr.cookies.count`, `tr.cookies.0`, `tr.cookies.1`… Aucun n'est déplacé. La clé de Claude, `anthropic.api_key`, suit la même forme mais n'appartient à aucune connexion. Un test vérifie ces noms.

### Les sources d'erreur

`app_errors.source` n'a plus de liste en SQL. `ErrorLog::record_error` la contrôle avec `catalogue::error_source_known` : les sources des courtiers du catalogue, plus `YAHOO`, `BINANCE`, `OPENFIGI`, `APP`, `ANTHROPIC`, `GOOGLE_NEWS`, `TREASURY`, `ECB` et `TRADINGVIEW`. Une source inconnue n'est jamais perdue : elle est écrite sous `APP`, sujet « source inconnue », avec son nom dans le message.

### Lire les connexions

`connections_list()` (`views/connexions.rs`) rend un `ConnectionsView` : les connexions configurées, `marketLive`, `toReview` et `serviceFailing`. `catalogue_list()` rend le catalogue, avec `available` (étape 8, lot 90). L'écran lit ces deux commandes et ne déduit rien lui-même.

#### L'état d'une connexion (`ConnectionStatus`)

Une liste fermée, calculée en Rust par `status_of` à partir de la session, des identifiants enregistrés, des données et des erreurs récentes :

| Valeur | Quand |
|---|---|
| `NOT_SET_UP` | Aucun identifiant enregistré, aucun compte rattaché, jamais synchronisée. Pas de carte : la connexion n'est pas dans `connections`, et son courtier est dans « Ajouter un courtier » |
| `UP_TO_DATE` | Connectée, aucune erreur de sa source dans les 10 dernières minutes |
| `CONNECTING` | Reconnexion en cours |
| `ACTION_NEEDED` | Le courtier attend un code ou une confirmation ; `action` vaut alors `CODE` ou `CONFIRMATION` |
| `FAILING` | Connectée, mais une erreur de sa source (`error_source` du catalogue) dans les 10 dernières minutes. Les écarts de quantité (`APP`, `positions`) n'en sont pas une |
| `DISCONNECTED` | Pas connectée, mais configurée : des identifiants, des comptes ou une synchronisation passée |

Une connexion est **à revoir** (`toReview`) quand son état est `ACTION_NEEDED`, `FAILING` ou `DISCONNECTED`. `serviceFailing` dit qu'un service qui n'est pas un courtier (Yahoo, Binance, Claude, `APP` sauf les écarts de quantité) a échoué dans les 10 dernières minutes : la barre du haut le dit à part.

La présence d'identifiants est lue une fois au démarrage dans le coffre (`TrSession::prepare_resume`), puis suivie à chaque connexion et déconnexion. Elle n'est jamais relue à l'affichage. Aucune migration : la ligne `tr` de `connections` existe dans toute base v9, mais sans identifiant, compte ni synchronisation elle est `NOT_SET_UP` et n'a pas de carte.

La valeur d'une connexion est la somme de `Entry::value` de ses comptes (`Entry` porte `connection_id`) : aucun calcul nouveau. Elle est absente en mode discret (réglage `ui.discret`) et `valueIsClose` dit qu'elle compte une dernière clôture.

#### `marketLive`

Un seul booléen que l'écran lit à la place de « Trade Republic est-il connecté ? » : vrai quand la source de marché en temps réel répond. Aujourd'hui, il vaut l'état `Connected` de la session `tr` (`AppState::market_live`). Quand Yahoo prendra le relais, seul ce calcul changera.

#### L'événement `connections-changed`

Émis (`sync::Event::ConnectionsChanged`) à chaque `mark_synced` (`store_holdings`, `store_operations`), à chaque changement de statut de la session, et à chaque erreur écrite sous la source d'un courtier du catalogue (`ErrorLog::on_source`). Pas à une erreur de Yahoo. L'écran relit alors `connections_list`. L'événement `status` reste pour le formulaire de connexion de Trade Republic.

#### Synchroniser maintenant

`connection_sync(id)` et `connections_sync_all()` envoient `Request::Now` à la synchronisation : elle relit les positions, puis les opérations, par les lectures qui existent déjà (aucun appel nouveau). Deux demandes rapprochées n'en font qu'une (`NowGate`). Une connexion qui n'est pas vivante répond `NotConnected`, sans rien écrire au journal.

#### « Synchro en échec » : la cause et quoi faire

- **Ce qui compte** : une erreur de la source du courtier dans les dix dernières minutes, sauf une question sur un seul titre (`INSTRUMENT_TOPICS` : fiche, historique, cours, actualités…). Un titre que Trade Republic ne cote pas ne dit rien de la connexion ; l'erreur reste au journal.
- **Quand cela s'arrête** : dès que positions et opérations ont été relues sans échec (`connections::mark_whole`, réglage `connexion.lue.<id>`), ou après dix minutes.
- **La cause** : `failure` (`views/panne.rs`) porte la phrase affichée et le premier geste à proposer (`SYNC`, `RECONNECT`, `WAIT`). Une réponse brute du courtier n'est jamais montrée.
- **Se reconnecter** : `connection_reconnect(id)` rouvre la session avec ce que garde le coffre, puis relit tout. Trade Republic peut demander une confirmation sur le téléphone. Sans identifiants gardés, l'écran ouvre le formulaire.
- **Les clôtures de Trade Republic** ne sont demandées que pour ses propres titres, et à côté du reste : elles ne retardent ni les cours en direct, ni « Synchroniser maintenant ».

#### Aucun nom de courtier dans les écrans

La vue Connexions, l'indicateur et le panneau d'état de la barre du haut, le démarrage, les états vides et l'entrée de la palette ne nomment aucun courtier : ils lisent le catalogue, les capacités et l'état rendus par Rust. Seule exception, le formulaire de connexion propre à chaque courtier (`src/ui/connexions/`), choisi par `formulaires.ts` à partir du code du catalogue.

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

1. **Une variante** de `Connector` (`broker/mod.rs`) et de `Access` (un courtier à levier n'a pas de variante d'`Access` : `open` rend `None`, voir « La connexion d'IG »), avec ses trois cas (`of_broker`, `broker`, `capabilities`) et son cas de `Connector::open`. Le compilateur désigne chaque `match` à compléter.
2. **Un fichier** `broker/<courtier>.rs` : les trois lectures du contrat (`accounts`, `positions`, `operations`), qui rendent les types de `broker/model.rs` et traduisent le vocabulaire du courtier en `Kind` et en `Flow`. Rien ici n'écrit en base.
3. **Une ligne au catalogue** (`broker/catalogue.rs`) : code, nom, pays, accès, familles, source d'erreur, couleur. Si le courtier a une source d'erreur nouvelle, elle est celle de cette ligne : `app_errors` n'a pas de liste (D4).
4. **Une liste autorisée** : si le connecteur parle à une interface, ses appels sont écrits dans une table comme celle de Trade Republic et vérifiés par un test de lecture seule du même genre. Un accès par fichier n'en a pas.
5. **Les échantillons** : des réponses réelles anonymisées dans `docs/<courtier>-samples/`, que les tests du connecteur rejouent comme `docs/tr-samples/` ; l'identifiant de connexion (`<connexion>.<nom>` pour les secrets, D3) ; les identifiants de comptes sont préfixés par la connexion (`broker::account_id`).
6. **Les tests de photographie** : une base figée avec des comptes du courtier, dont un compte `LEVERAGED` s'il en a, et les écrans photographiés comme ceux du lot 81. Le résultat des écrans existants ne doit pas bouger.
7. **Un formulaire de connexion**, si la connexion se fait par saisie : `src/ui/connexions/<courtier>.ts`, qui rend un `ConnectionForm` (`element`, `hasStep`), et une ligne dans la table de `formulaires.ts` (code du catalogue → formulaire). Sans formulaire, la ligne « Ajouter un courtier » de la vue Connexions est inactive : « Pas encore disponible ». Un accès par fichier aura son propre panneau, de la même façon.


## La connexion d'IG (étape 9, lot 99)

IG est une variante de `Connector` (`Connector::Ig`) et une ligne du catalogue (code `IG`, connexion `ig`, source d'erreur `IG`). Un courtier à levier ne passe pas par `Access` : `Connector::open` rend `None` pour lui, et sa synchronisation est `sync/leverage.rs`, qui copie comptes, soldes, positions, marchés, cours et opérations dans les tables `lev_*` de la version 10, **une transaction par compte**. Le contrat comptant (`accounts`, `positions`, `operations` de `Access`) ne change pas.

- **Les secrets** : `ig.apikey`, `ig.username`, `ig.password`, `ig.env` (`demo` ou `live`), dans le même coffre que ceux de Trade Republic (`secrets::IgVault`). Ils ne sont écrits **qu'après** que IG a accepté la connexion. « Se déconnecter et oublier mes identifiants » (`connection_logout(id)`) efface ceux de la connexion donnée et d'aucune autre ; les données lues restent, datées, et la carte dit « Déconnecté ». `auth_logout` a disparu.
- **La vie de la connexion** (`ig/link.rs`, `IgLink`) : au formulaire, la connexion s'ouvre, les identifiants sont gardés, la connexion `ig` est créée dans `connections` (une seule par courtier), puis la lecture démarre. Au lancement de l'application, `resume` relit le coffre et reconnecte seule, sans rien demander. Un refus d'IG à la reconnexion n'est **pas** retenté (un mot de passe faux répété bloquerait le compte) : la carte dit « Déconnecté » et offre « Se connecter ». Une panne de réseau, elle, est retentée toutes les minutes (« Reconnexion… »).
- **La lecture** : au branchement, puis toutes les 30 minutes, ou à la demande (« Synchroniser maintenant »). Un compte dont la lecture échoue garde ce qu'il avait et les autres sont lus quand même ; la connexion n'est datée (`last_sync_at`, `data_as_of`) que si tout a été lu. L'historique remonte d'un an à la première lecture, puis d'une semaine avant la dernière opération connue (une opération déjà écrite n'est pas réécrite).
- **Les échecs** : un échec d'IG s'écrit sous la source `IG` et la carte dit « Synchro en échec » pendant dix minutes, ou jusqu'à une lecture complète réussie. Ce que cette version ne sait pas lire (type de compte, type d'opération, ligne illisible) s'écrit sous `APP`, sujet `levier` : dit, mais jamais compté comme une panne de service.
- **Changer d'environnement** (démo puis réel, ou l'inverse) oublie les comptes lus de l'autre environnement (`lev_*` de la connexion ; les marchés et les cours restent) : ce n'est pas le même compte, et ce qui avait été lu n'est qu'une copie.
- **La carte** : les comptes (« Spread betting », « CFD »), le **capital** (soldes plus gains en cours, D5) quand tous les comptes sont en euros et lus, rien sinon. Le gain en cours, la marge, l'exposition et le levier viennent au lot 100.

## Ce que vaut un compte à levier (étape 9, lot 100)

Un compte à levier ne vaut pas ce que valent ses positions. Trois chiffres, **toujours séparés, jamais additionnés** (`domain/leverage.rs`, fonctions pures) :

| Chiffre | Définition | Où |
|---|---|---|
| **Capital** | les fonds du compte plus les gains et pertes en cours (`balance + profitLoss`) ; la marge n'est pas ajoutée, elle est déjà dans les fonds | la valeur de la carte, le total du haut (lot 101) |
| **Exposition** | somme des positions : taille × cours × taille du contrat, toujours positive (une vente expose autant qu'un achat) ; ce n'est pas l'argent de la personne | le détail du compte, jamais dans un total |
| **Levier** | exposition ÷ capital ; pas de ratio quand le capital n'est pas positif | le détail du compte |

Le **gain en cours d'une position** est calculé par Vigie : achat `(cours de vente − niveau d'ouverture) × taille × contrat`, vente `(niveau d'ouverture − cours d'achat) × taille × contrat` (un achat se ferme en vendant, au prix `bid` ; une vente se ferme en rachetant, au prix `offer`). Sans cours, pas de gain : Vigie n'en devine pas. Le **gain en cours du compte** est celui que donne IG ; Vigie contrôle à chaque lecture que la somme de ses propres gains retombe dessus (un demi-euro plus un pour cent d'écart toléré) et écrit l'écart au journal (`APP`, sujet `levier`) sans bloquer : c'est ce contrôle qui dira, sur le compte démo, si la formule est exacte pour chaque type de marché.

**Pas de conversion de devise.** Si une position n'est pas dans la devise du compte, ou n'a pas de cours, l'exposition, le levier et la somme des gains du compte sont inconnus (« — » à l'écran) plutôt que faux ; le capital, lui, reste celui d'IG. La valeur de la carte n'est donnée que si tous les comptes sont en euros et lus.

À l'écran : la carte montre le capital et « gains en cours » ; « Voir le détail » ouvre, sous la carte, chaque compte (capital, gains en cours, marge utilisée, disponible, exposition, levier) et ses positions (marché, sens, taille, niveau d'ouverture, cours, gain en cours). Le mode discret masque les montants et les tailles. Les écrans lisent `views/leverage.rs` (commande `leverage_view`) et ce que la connexion *peut faire* (la famille `LEVERAGED`), jamais son nom. **Fiscalité** : aucun calcul pour ces comptes ; une phrase le dit une fois, dès qu'une connexion en a un.

## Le total du haut et le détail du jour (étape 9, lot 101)

La barre du haut garde un **total général** et un **gain du jour général** : le capital des comptes à levier (en euros, lus au moins une fois) s'y ajoute, jamais leur exposition. Le gain du jour d'un compte à levier est la variation de son capital depuis la dernière lecture de la veille (à défaut, la première du jour), **moins les dépôts et retraits** survenus depuis : un dépôt n'est pas un gain. Sa courbe vient des lectures enregistrées à chaque synchronisation (`lev_balances`), sans appel de plus à IG. Le détail est dans `views/leverage_day.rs`.

Un clic sur le gain du jour ouvre le détail, avec la rangée d'onglets **« Tous »** puis **un par connexion**, nommés d'après la connexion (`connections_list`). La rangée n'existe qu'à partir de deux connexions. Un onglet donne le total de la connexion (« Capital » pour un compte à levier, « Valeur » sinon), son gain du jour, sa courbe et ses lignes ; chaque compte à levier est une ligne, sans titre à ouvrir ni « Pourquoi ? ». La somme des onglets est « Tous », au centime près (tests `day_curve_tests`) : chaque ligne part de la même clôture que le portefeuille entier.

Ce qui ne change pas : les périodes autres qu'« Aujourd'hui », la courbe des derniers jours, les positions, l'icône de la barre des tâches et les outils de Claude restent ceux des comptes au comptant (aucun historique des comptes à levier). Les comptes hors euro sont laissés de côté, sans conversion.

## Les cours d'IG, une fois par minute (étape 9, lot 102)

Entre deux lectures complètes (toutes les 30 minutes, ou sur demande), la connexion de IG **rafraîchit une fois par minute** (`sync/leverage.rs`, `refresh_prices`) :
- les cours de **tous les marchés des positions ouvertes, en un seul appel** (`GET /markets?epics=…`, 50 marchés par appel au plus) ;
- les chiffres des comptes (`GET /accounts` : fonds, marge, gain en cours, disponible).

Soit **deux appels par minute** en régime normal, dans le budget de 10 (D10) ; **aucun appel** quand aucune position n'est ouverte. Les deux sont écrits ensemble ou pas du tout : le gain que Vigie calcule à partir des cours continue de retomber sur celui du compte (le contrôle du lot 100 ne crie pas à tort), et le capital, la courbe du jour et le total du haut suivent à la minute. La date des données de la carte (`data_as_of`) est celle du rafraîchissement ; `last_sync_at` reste celle de la dernière lecture complète.

- **Un marché qui répond sans cours** garde le dernier connu.
- **Si les fonds ou la marge ne sont plus ceux de la dernière lecture** (une position ouverte ou fermée, un dépôt, des frais), rien n'est écrit : les positions gardées ne sont plus celles de ces chiffres. Une lecture complète est demandée, **au plus une toutes les 5 minutes** ; en attendant, le rafraîchissement suivant refait le test. C'est aussi ce qui évite un faux gain le temps que l'historique rattrape un dépôt.
- **Un appel qui échoue** laisse ce qui était là et s'écrit au journal (`IG` / `prices` ou `accounts`) : la connexion passe en panne si cela dure, comme pour une lecture complète. Le délai croissant du client sur un refus pour quota vaut aussi ici.
- **Les lectures de chaque minute** (`lev_balances`) ne servent qu'à la courbe du jour : au-delà de 3 jours, une seule est gardée par jour (`thin_balances`, à chaque lecture complète).

### Ce que la page Marge lit en plus (PLAN-17)

Après chaque lecture complète, si le compte a des positions (`read_for_margin`, `sync/leverage.rs`) :

- **les règles des marchés tenus**, une fois par jour, en un appel (`lev_market_rules`) ;
- **leurs bougies d'un jour**, dans la même série que le graphique : 400 à la première lecture, puis les manquantes, au plus toutes les 6 heures.

Un échec s'écrit au journal sous `APP` / `levier` et ne met pas la connexion en panne : la page se passe alors de ce qui manque, et le dit.

Dans l'atelier (`views/leverage_trial.rs`), seulement quand la personne le demande :

- **« Chercher »** : un appel `/markets?searchTerm=…`. Les options sont retirées du résultat ;
- **choisir un marché** : un appel pour ses règles et son cours, puis ses bougies d'un jour, soit 400 points du quota la première fois. Rien n'est relu tout seul ensuite tant qu'il n'est pas détenu.

## La liste autorisée des appels à IG (étape 9, lot 98)

Vigie ne fait que lire chez IG. Les seules écritures sont l'ouverture de session (`POST /session`) et le choix du compte que la session lit (`PUT /session`, autorisé par l'utilisateur le 18 décembre 2026) : aucune ne passe d'ordre ni ne modifie un compte. Le test `ig/read_only.rs` compare la table `Call` de `ig/mod.rs` à celle-ci : **un appel nouveau fait échouer le test tant qu'il n'est pas écrit ici, avec sa raison**. Aucun `DELETE` ni `PATCH`, et aucun chemin de négociation (`/positions/otc`, `/workingorders`…).

Colonnes : méthode, chemin, version (en-tête `Version`), accès (`lecture` ou `session`), raison.

<!-- liste-autorisee-ig:debut -->
| Méthode | Chemin | Version | Accès | Raison |
|---|---|---|---|---|
| POST | `/session` | 2 | session | ouvre la session avec l'identifiant et le mot de passe ; ne passe aucun ordre |
| POST | `/session` | 3 | session | ouvre la session sans le compte par défaut, quand IG refuse celui-ci (un compte d'actions) : les jetons durent une minute, Vigie rouvre alors la session au lieu de les renouveler ; ne passe aucun ordre |
| PUT | `/session` | 1 | session | choisit le compte que la session lit, sans en faire le compte par défaut ; ne passe aucun ordre |
| GET | `/accounts` | 1 | lecture | les comptes du client et leurs chiffres |
| GET | `/positions` | 2 | lecture | les positions ouvertes du compte lu |
| GET | `/history/transactions` | 2 | lecture | l'historique du compte lu, page par page |
| GET | `/markets` | 2 | lecture | les cours de plusieurs marchés en un appel (cinquante au plus), et leurs règles : taux de marge, taille minimale, devises (PLAN-17 D13) |
| GET | `/markets` | 1 | lecture | cherche un marché par son nom, seulement quand la personne cherche (PLAN-17 D16, autorisé par l'utilisateur le 30 décembre 2026) |
| GET | `/prices/{epic}` | 3 | lecture | les bougies du marché affiché, pour son graphique (PLAN-12 D11) |
<!-- liste-autorisee-ig:fin -->

Le rythme : au plus dix appels par minute sur toute la connexion (PLAN-9 D10). Sur un refus pour quota, Vigie attend (30 s, puis 60 s), essaie trois fois, puis renonce sans insister.

## Un onglet par courtier (étape 12)

Remplace la barre décrite au lot 101 : il n'y a plus de total ni de gain réunis en haut de l'écran.

- **L'onglet** (`ui/courtiers/onglets.ts`) : une carte de `connections_list`, dans l'ordre choisi (`ui.ordreCourtiers`), avec le gain du jour rendu par `brokers_day` pour ce seul courtier. Pas de gain quand il n'est pas connu (compte hors euro, rien de lu aujourd'hui), jamais zéro à la place.
- **La rangée du courtier** (`ui/entete.ts`) : ses pages dépendent de ce que la connexion *peut faire* (`viewsOf` dans `ui/views.ts`), jamais de son nom. `livePrices` donne le Screener ; la famille `LEVERAGED` donne la page « Positions », le levier et la marge ; la famille `INSURANCE`, ses pages « Positions » et « Bilan ».
- **La place** : page et titre ouverts, gardés par courtier (`ui.placeCourtiers`).
- **Ajouter un courtier** ne demande rien de plus ici : son onglet, sa couleur et ses pages viennent du catalogue et de ses capacités.

## L'import de XTB (étape 11)

XTB n'a pas d'interface ouverte à ses clients : Vigie lit **le fichier Excel** que la personne exporte, et ne fait **aucun appel réseau à XTB**. Le contenu du fichier est décrit dans [xtb.md](xtb.md), les échantillons inventés sont dans `xtb-samples/`.

- **La lecture** (`xtb/workbook.rs`, `xtb/statement.rs`) : fonctions pures ; 20 Mo et 2 millions de cellules au plus. Un fichier douteux (colonne absente, ligne d'achat ou de vente illisible, total faux, devise autre que l'euro) est refusé en entier. Les lignes de CFD sont comptées et laissées de côté.
- **Les titres** (`xtb/matching.rs`) : le fichier n'a pas d'ISIN. Vigie cherche chaque symbole chez TradingView, et chez Trade Republic quand il est connecté, puis contrôle l'ISIN (clé, puis OpenFIGI) ; il est gardé dans `instrument_aliases`. La recherche de TradingView (`market/tradingview.rs`) est celle de son site, pas une interface publiée : si elle change, la panne est écrite sous `TRADINGVIEW` et la saisie à la main reste. Aucun achat n'est écrit sans son ISIN.
- **L'import** (`xtb/import.rs`) : `preview` n'écrit rien ; `commit` écrit tout ou rien, dans une transaction. Une opération connue n'est pas réécrite : la même période importée deux fois n'ajoute rien, un fichier plus ancien ne ramène pas ses anciennes positions.
- **Les cours** (`sync/quotes.rs`) : clôtures Yahoo en euros, ou converties au taux de la BCE, dans `market_daily_close` ; relues toutes les 5 minutes. Un titre sans cours affiche « — ».
- **Retirer XTB** efface ses comptes et ses opérations, rien d'un autre courtier. Le fichier de la personne n'est ni copié ni touché.
- **Les tests de photographie** : `photographie_de_xtb` importe `complet.xlsx` sur la base figée et compare les pages à `tests/photographie/attendu-xtb/`.

## L'assurance vie de Linxea (étapes 14 et 15)

Linxea n'a pas d'interface ouverte à ses clients : Vigie lit **le Relevé de Situation PDF** que la personne donne, et ne fait **aucun appel réseau à Linxea**. Le fichier est décrit dans [linxea.md](linxea.md), les échantillons inventés sont dans `linxea-samples/`.

- **Ses propres tables.** La famille `INSURANCE` a `ins_contracts`, `ins_statements`, `ins_lines` (format 13), `ins_operations` et `ins_movements` (format 14). Rien n'entre dans `accounts`, `transactions` ni `broker_positions`.
- **La lecture** (`linxea/pdf.rs` puis `linxea/statement.rs`) : au moindre doute, le fichier entier est refusé. La bibliothèque `lopdf` n'ouvre que le texte.
- **L'ajout** (`linxea/import.rs`) : `preview` n'écrit rien ; `commit` écrit tout ou rien. Chaque relevé remplace les opérations du contrat ; un relevé qui en contient moins que Vigie est refusé.
- **Deux gains** (`domain/insurance.rs`, `views/insurance.rs`) : par support, parts × (cours − prix de revient) ; pour le contrat, valeur − versé, frais et supports vendus compris. Un contrat ajouté depuis l'ancien export Excel n'a que le premier jusqu'à son premier relevé.
- **La courbe** : chaque jour, les parts détenues × clôture, plus le fonds en euros. Sans clôture qui s'accorde avec les opérations, le dernier prix donné par l'assureur.
- **Les cours** (`sync/quotes.rs`, `follow_insured`) : clôtures par ISIN, supports vendus compris. Une place n'est gardée que si sa clôture est à 1 % près de la valeur de part le même jour.
- **Les écrans** (`ui/assurance/`) : Positions, Bilan et Opérations. Le numéro du contrat ne sort de la base que masqué.
- **Retirer Linxea** (`import_remove`) efface ses relevés et ses opérations, rien d'un autre courtier.
- **La photographie** : `photographie_de_linxea` compare les réponses à `attendu-linxea/` ; `photographie_des_ecrans_avec_une_assurance_vie` prouve que les pages de Trade Republic ne changent pas d'un octet.

## Les comptes bancaires de BoursoBank (étape 19)

Accès non officiel, en lecture seule. Le code est dans `bourso/` ; les décisions sont dans [PLAN-19](../../PLAN-19.md).

- **Ses propres tables** : `bank_balances` et `bank_operations` (format 17), `bank_categories` (format 18). Un test refuse que le reste du code les lise : ni l'assistant, ni le briefing, ni la valeur des placements.
- **Le site** (`bourso/site.rs`) : liste fermée d'adresses. Le mot de passe sert une fois et n'est pas gardé. Un clavier inconnu n'envoie rien.
- **La lecture** (`bourso/link.rs`, `db/bank.rs`) : tout ou rien ; les 45 derniers jours sont relus, le reste est gardé.
- **Les dépenses** (`domain/banque.rs`) : une sortie retrouvée chez un courtier ou sur un autre compte suivi n'en est pas une. Le choix de la personne passe avant tout.
- **Les écrans** (`ui/banque/`) : Comptes et Dépenses ; essai avec une banque inventée dans `scripts/etape19.html`.
- **Déconnecter** efface les comptes, les opérations, les catégories choisies et la session.
