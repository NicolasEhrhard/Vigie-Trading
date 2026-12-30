# IG : ce que l'API officielle rend (lot 96)

Document de l'étape 9 (PLAN-9). Il fixe ce que Vigie lit chez IG, et les décisions D2, D4 et D6 du plan.

## D'où viennent ces informations, et ce qui n'est pas confirmé

La référence officielle d'IG (`labs.ig.com`, `net-labs.ig.com`) **refuse les lectures automatisées** (erreur 500, puis accès refusé 403) : je ne l'ai pas contournée. Les chemins, versions et champs ci-dessous viennent de deux sources publiques :

- le guide de l'API REST d'IG, pour l'authentification (clé dans `X-IG-API-KEY`, jetons `CST` et `X-SECURITY-TOKEN` rendus par `POST /session`) ;
- le code d'un client libre très utilisé (`trading-ig`, `rest.py`), qui appelle ces chemins avec ces versions et ces champs depuis des années.

Les réponses de `docs/ig-samples/` sont **inventées** à la main, à la forme de ces sources : aucune ne vient d'un vrai compte (dépôt public, PLAN-9 § 0.1). Tout ce qui suit est donc **à confirmer sur le compte démo de l'utilisateur** avant de s'y fier. La liste est en fin de document. Rien ne se calcule avant ce contrôle : le lot 98 ne sort aucun chiffre vers l'écran tant que le compte démo n'a pas confirmé la section « À confirmer ».

## Les appels de lecture

Adresse : `https://api.ig.com/gateway/deal` (réel) ou `https://demo-api.ig.com/gateway/deal` (démo). En-têtes : `X-IG-API-KEY`, puis `CST` et `X-SECURITY-TOKEN` après l'ouverture de session ; en réponse comme en demande, JSON. Chaque appel porte aussi une version (en-tête `Version`).

| Appel | Version | Sert à | Réponse (échantillon) |
|---|---|---|---|
| `POST /session` | 2 (3 en secours) | Ouvrir la session. Ne passe aucun ordre. Le corps porte `identifier` et `password` | `session.json` |
| `GET /accounts` | 1 | Les comptes du client et leurs chiffres | `accounts.json` |
| `GET /positions` | 2 | Les positions ouvertes du compte de la session, avec le marché de chacune | `positions.json` |
| `GET /history/transactions` | 2 | L'historique : positions fermées, dépôts, retraits. Paramètres `type`, `from`, `to`, `pageSize`, `pageNumber` | `transactions.json` |
| `GET /markets?epics=…&filter=SNAPSHOT_ONLY` | 2 | Les cours de plusieurs marchés en un seul appel (au plus 50 `epic`) | `markets.json` |

Jamais appelés (PLAN-9 D8) : tout ce qui ouvre, modifie ou ferme une position, tout ordre en attente, la liste de suivi.

## Décisions tranchées

### D2 — La session

Version 2 d'abord (jetons `CST` et `X-SECURITY-TOKEN`). Si le compte par défaut n'est pas un compte à levier, la version 2 peut échouer : le client libre bascule alors sur la version 3 (jetons OAuth de 60 secondes, avec l'en-tête `IG-ACCOUNT-ID`), que le lot 98 prévoit en secours.

**`PUT /session`, autorisé par l'utilisateur le 18 décembre 2026.** `GET /positions` lit le compte « préféré » de la session. Pour lire un autre compte, Vigie change le compte de la session par `PUT /session` (corps : `accountId`) : ce n'est pas un ordre et cela ne modifie rien au compte. C'est une écriture, ajoutée à la règle du PLAN-9 § 0.4 (`GET` et `POST /session`), écrite dans la liste autorisée avec sa raison et vérifiée par le test de lecture seule. Vigie lit chaque compte à tour de rôle, puis remet le compte préféré. Aucun autre `PUT`, `POST` ni `DELETE` n'est permis.

Le mot de passe peut devoir être chiffré (`GET /session/encryptionKey`, clé publique RSA) dans certaines régions. À confirmer (§ ci-dessous) : si le compte démo de l'utilisateur ne le demande pas, ce n'est pas écrit.

### D4 — Identifier un instrument : l'`epic`, pas l'ISIN

Aucun champ d'ISIN dans les positions, les marchés ni les transactions rendus par ces appels. **Un marché IG vit dans sa propre table, `lev_instruments`, clé `epic`** (migration v10, PLAN-9 § 3, validée le 18 décembre 2026) : il n'entre jamais dans `instruments`, dont la clé est l'ISIN. Conséquences :

- une position IG s'affiche sous le nom du marché (`instrumentName`) et son `epic`, jamais sous un ISIN ;
- aucun cours Yahoo, aucune fiche de société, aucune actualité ne sont cherchés pour un marché IG : c'est dit calmement (« Marché IG : pas de fiche ») ;
- les opérations (`/history/transactions`) ne portent **pas** l'`epic`, seulement le nom du marché (`instrumentName`) : Vigie les rattache au marché par ce nom quand un seul marché le porte, et garde `epic` vide sinon.

### D6 — Ce que vaut un compte, et le gain d'une position

- **Capital d'un compte** = `balance.balance` + `balance.profitLoss` (le solde, plus le gain ou la perte en cours rendus par IG). C'est `Balance::capital` dans `ig/models.rs`.
- **Marge utilisée** = `balance.deposit`. **Disponible** = `balance.available`.
- **Gain en cours d'une position** : calculé par Vigie, jamais lu. Achat (`BUY`) : `(bid − level) × size × contractSize` ; vente (`SELL`) : `(level − offer) × size × contractSize`. Où `level` est le niveau d'ouverture et `bid` / `offer` le cours actuel du marché de la position. `contractSize` vaut 1 dans les échantillons ; s'il est absent, 1.
- **Contrôle** : la somme des gains calculés de toutes les positions du compte doit retomber sur `balance.profitLoss`, à une marge près (arrondis et écarts de change). Un écart plus grand est écrit au journal comme les écarts de quantité de Trade Republic (source `APP`), sans bloquer. C'est ce contrôle qui dira, sur le compte démo, si la formule est exacte pour chaque type de marché.
- **Opérations** : une ligne `DEAL` est une position fermée ; son `profitAndLoss` est le gain réalisé. `DEPO` et `WITH` sont un dépôt et un retrait (`flow` `DEPOSIT` et `WITHDRAWAL`, déjà dans `classify.rs`). Tout autre type (frais de financement, ajustement de dividende, intérêts…) est `OTHER` et signalé tant qu'il n'est pas vu sur un vrai compte.

## Vu sur un vrai compte (22 décembre 2026)

Compte réel en français. Il répond au point 1 ci-dessous.

| `transactionType` | Ce que c'est |
|---|---|
| `ORDRE` | Position fermée (`DEAL` dans un compte en anglais) |
| `DEPO` / `WITH` | Un crédit / un débit, **pas** forcément un dépôt / un retrait. Le nom de la ligne dit ce que c'est |
| `DIVIDEND` | Ajustement de dividende |
| `CHART` | Frais du service de graphiques |

Sous `DEPO` et `WITH`, d'après `instrumentName` : versements et retraits (« Paiement par carte », « Apple Pay Deposit », « Paypal withdrawal », « Retourné sur la carte bancaire »), virements entre ses comptes (« Funds Transfer to / from … »), primes d'options à barrière (« Option premium received … », « Prime option payée … »), et tout le reste en frais (financement, intérêts, charge administrative, `COMM`, `IFTT`, `CRPREM`). `cashTransaction` vaut faux partout : il ne sert à rien ici. Les options à barrière n'ont aucune ligne `ORDRE`, seulement leurs primes.

## À confirmer sur le compte démo de l'utilisateur (avant le lot 100)

| # | Question | Ce que ça change |
|---|---|---|
| 1 | Les noms exacts des types de transaction (`DEAL`, `DEPO`, `WITH`, et ceux des frais et ajustements) | Le classement de `classify.rs` |
| 2 | Le format exact des montants de `profitAndLoss` (marque de devise avant ou après le signe, séparateur de milliers) | `amount_of` |
| 3 | La formule du gain en cours est-elle exacte pour un indice, une action, une devise ? Et que vaut `contractSize` ? | D6, le contrôle ci-dessus |
| 4 | Le capital est-il bien `balance + profitLoss` ? | D5 et D6, le total du haut |
| 5 | La version 2 de la session marche-t-elle avec le compte de l'utilisateur, ou faut-il la version 3 ? | D2 |
| 6 | Le mot de passe doit-il être chiffré ? | D2 |
| 7 | La version 3 (compte désigné par en-tête) permet-elle de lire chaque compte sans `PUT /session` ? | D2 |
| 8 | Le quota réel de la clé (`GET /operations/application`) | D10, la cadence |
| 9 | Le format des dates `from` et `to` de l'historique (Vigie envoie `2026-12-01T00:00:00`) et la taille de page acceptée (100) | `ig::IgClient::transactions` |
| 10 | Le corps de `PUT /session` (Vigie envoie `accountId` et `defaultAccount: false`) et son effet : le compte préféré du client ne doit pas changer | D2, `ig::IgClient::choose` |
| 11 | Le nom des champs en majuscules (`createdDateUTC`, `updateTimeUTC`) et la présence de `contractSize` dans les positions | `ig/models.rs` |
| 12 | (lot 100) La marge d'une position : l'API la donne-t-elle sans appel de plus (sinon Vigie ne montre que la marge du compte) ? | l'écran des positions |
| 13 | (lot 102) `GET /accounts` rend-il un `profitLoss` qui suit les cours à la minute, et le `snapshot` de `GET /markets` est-il retardé (`delayTime`) ou sans cours quand le marché est fermé ? | la minute de rafraîchissement, le contrôle du gain |
| 14 | (lot 101) Au premier rafraîchissement d'un jour, le gain du jour part-il bien de la dernière lecture de la veille, et un dépôt ou un retrait est-il listé dans l'historique à temps pour ne pas fausser le gain ? | le gain du jour d'IG |
| 15 | (essai du 21/12) La connexion, en réel puis en démo, a répondu `error.public-api.failure.stockbroking-not-supported`, même avec le compte CFD en vue par défaut et dans l'API Companion d'IG. **Lot 104 :** quand la session v2 est refusée pour cette raison, Vigie ouvre une session **v3** (jeton d'une minute, compte nommé à chaque appel par `IG-ACCOUNT-ID`, aucun `PUT /session`), puis rouvre la session quand le jeton est épuisé (pas de `refresh-token`). Essai sur le compte démo du 21/12 : la session v3 s'ouvre (plus de refus au login), mais `GET /accounts` répond `error.public-api.failure.product-code-not-allowed` quand l'en-tête `IG-ACCOUNT-ID` nomme le compte par défaut (celui d'actions). Sans compte nommé, le même appel répond une erreur 500 (`accountDetails failure: null`) : IG essaie le compte par défaut. **Lot 104 (suite) :** le formulaire a un champ facultatif « numéro du compte CFD ou spread betting » ; Vigie le nomme à la session v3 (jamais le compte par défaut), et ne tente pas la v3 sans lui. À confirmer : `GET /accounts` rend-il alors tous les comptes ? Le numéro de compte démo se lit-il bien dans Mon IG ? Et : `GET /accounts` rend-il bien tous les comptes du client, compte d'actions compris, ou le refuse-t-il aussi ? Vigie lit-il alors le compte CFD ou spread betting quand on le nomme ? | la connexion, donc tout |
| 16 | (lot 120) `GET /prices/{epic}` (version 3) : la forme de la réponse (`snapshotTimeUTC`, `openPrice.bid` / `ask`, `lastTradedVolume`, `metadata.pageData`) pour un indice, une devise et une action | le graphique : sans ces champs, aucune bougie |
| 17 | (lot 120) Le quota d'historique de cours (`metadata.allowance`) et le code d'erreur quand il est épuisé : Vigie attend un code qui contient `historical-data-allowance` | combien de marchés et d'unités on peut ouvrir dans la semaine, et le message affiché |

Pour répondre, **il n'y a pas de commande de contrôle à part** (le lot 99 l'avait envisagée) : elle aurait été un second chemin de lecture à garder en lecture seule. La première connexion au compte démo (lot 103) est le contrôle : Vigie lit comme il le fera toujours, et une réponse qu'il ne comprend pas s'écrit dans le journal des erreurs, sous la source `IG` et le nom de l'appel (`accounts`, `positions`, `operations`), avec le nom du champ fautif. Ce journal reste sur la machine de l'utilisateur ; s'il en partage une ligne, il relit qu'elle ne montre ni montant ni identifiant (le texte d'une erreur de type peut citer la valeur reçue).

## L'essai sur ton compte démo, puis réel (lot 103)

C'est le seul contrôle que je ne peux pas faire : il demande ta clé et tes identifiants, que je n'utilise jamais. Dans l'ordre :

1. Crée ou ouvre ton compte **démo** IG et sa clé d'API (réglages du compte IG). Dans Vigie, onglet **Connexions → Ajouter un courtier → IG**, environnement **Démo**. Vigie ne fait que lire.
2. Regarde l'onglet IG, page **Positions** : à droite, capital, gains en cours, marge, disponible, exposition et levier ; à gauche, tes positions ; au milieu, le graphique de la position choisie, avec son niveau d'ouverture, son stop et sa limite. Compare ces chiffres à ceux de l'écran d'IG.
3. Si une ligne du **journal des erreurs** (source `IG`, ou `APP` / `levier`) apparaît, c'est un point de la liste ci-dessus : relis-la avant de la partager (elle peut citer une valeur reçue), puis dis-moi laquelle.
4. Laisse tourner quelques minutes (une lecture complète tous les 30 min, un rafraîchissement chaque minute) et regarde l'onglet **IG** du détail du jour : la courbe doit bouger.
5. Seulement ensuite, ajoute le compte **réel**, avec l'environnement **Réel**.
6. Une réponse du compte démo qui contredit un point de la liste ci-dessus se corrige dans le code et dans `docs/ig-samples/` (échantillons inventés : jamais de copie d'une vraie réponse).

## Le contrôle avant le calculateur de marge (PLAN-17, lots 160 et 161)

La page Marge a besoin de quatre choses jamais vues sur un vrai compte : le taux de marge d'un marché, sa taille minimale, le change, et le quota d'historique. Une commande les vérifie, et compare aussi les gains et la marge calculés à ceux d'IG. **Seul le propriétaire du compte la lance** : elle ouvre une session avec les identifiants que Vigie garde sur sa machine.

```powershell
cd app/src-tauri
$env:VIGIE_CONTROLE_IG = "oui"; cargo test --lib controle_ig_reel -- --ignored --nocapture; Remove-Item Env:VIGIE_CONTROLE_IG
```

- Elle passe par `IgClient`, donc par la même liste d'appels autorisés : aucun ordre possible, et rien n'est écrit dans la base.
- Son résultat ne contient **ni montant, ni taille, ni nom de marché, ni identifiant** : des taux, des devises, des types de marché et des « oui / NON ». Il peut être copié tel quel.
- Elle demande 250 séances d'un seul marché, prises sur le quota d'historique de la semaine.
- Sans position ouverte, elle ne contrôle que la recherche, les règles d'un marché et le quota.
- Le change : quand une position est dans une autre devise, elle essaie quatre façons de lire le taux d'IG et montre laquelle retombe sur ses chiffres.

`filter=ALL` et les noms de champs (`marginFactor`, `marginDepositBands`, `currencies`, `dealingRules.minDealSize`, `metadata.allowance`) viennent du client libre et du guide : lus sans erreur le 30 décembre 2026.

**Résultat du 30 décembre 2026**, sur le vrai compte (quatre comptes CFD en euros, **aucune position ouverte**) :

| Question | Réponse |
|---|---|
| Taux de marge et tranches | Donnés, en `PERCENTAGE` ; 4 tranches pour l'indice essayé |
| Taille minimale | Donnée (0,01) |
| Recherche d'un marché | Marche |
| Historique d'un jour | 250 séances rendues sur 250 |
| Quota d'historique | 10 000 points par semaine ; un an d'un marché en coûte 250 |
| Marge et gains calculés, change, options à barrière | **Pas vus** : il faut des positions ouvertes. Relancer alors la commande |

## Essayer sans compte : le faux serveur et `VIGIE_IG_URL` (lot 99)

Le faux serveur des tests peut aussi être lancé seul, pour essayer les écrans sans aucun compte IG. Il rejoue les échantillons inventés de `docs/ig-samples/` et ne sort jamais de la machine.

```powershell
cd app/src-tauri
cargo test serve_the_fake_ig_for_a_trial -- --ignored --nocapture
```

Il écoute sur `127.0.0.1:18765` (`VIGIE_FAUX_PORT` change le port) pendant une heure. Dans un autre terminal, Vigie de développement se branche dessus, **sur une copie des données** :

```powershell
$env:VIGIE_DATA_DIR = "<un dossier de copie>"
$env:VIGIE_IG_URL = "http://127.0.0.1:18765"
npx tauri dev
```

`VIGIE_IG_URL` n'est lue que par une version de développement, que si `VIGIE_DATA_DIR` est posée (donc avec le coffre d'essai, jamais le vrai) et que pour une adresse de cette machine (`127.0.0.1`, `localhost`, `[::1]`) : la version publiée l'ignore, et une faute de frappe ne peut pas envoyer d'identifiants ailleurs. Dans le formulaire, n'importe quelle clé, identifiant et mot de passe sont acceptés par le faux serveur : ne saisis pas de vrais identifiants.
