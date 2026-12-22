# Étude, étape 13 : Interactive Brokers (IBKR)

Étude du 22 décembre 2026. Les maquettes ([maquettes/ibkr.html](maquettes/ibkr.html)) sont **validées par l'utilisateur** le même jour ; le lot 125 attend ses fichiers. Point de départ : `main`, après `cfd2001`, Vigie 0.14.0, SQLite v11. Elle prolonge [PLAN.md](PLAN.md) à [PLAN-12.md](PLAN-12.md). Les lots 119 à 124 sont pris par la partie B de PLAN-12 : ceux-ci commencent au 125.

## Verdict

IBKR est faisable, en lecture seule **par construction**, avec ses rapports « Flex » : des fichiers XML que le client compose lui-même dans son espace IBKR. Deux façons d'obtenir le même fichier : le télécharger à la main (comme XTB), ou laisser Vigie le demander avec un jeton qui ne sait que lire des rapports.

C'est plus simple que XTB sur un point (IBKR donne l'ISIN, rien à associer à la main) et plus difficile sur trois : les devises, la marge et les produits dérivés, et l'historique limité par fichier.

## 1. Les accès possibles

| Accès | Ce qu'il demande | Ordres possibles | Verdict |
|---|---|---|---|
| **Flex Web Service** | un jeton et un numéro de requête | non, rapports seulement | **retenu** |
| **Fichier Flex XML** téléchargé à la main | rien | non | **retenu**, et obligatoire pour l'historique ancien |
| Web API « Client Portal Gateway » | un programme Java d'IBKR à faire tourner, connexion à la main avec identifiant, mot de passe et double facteur, à refaire chaque jour | oui | écarté (§ 8) |
| API de TWS / IB Gateway | IB Gateway ou TWS ouvert et connecté sur le poste | oui, sauf réglage « Read Only » (actif par défaut) | **option**, palier 3 |
| OAuth de la Web API | réservé aux comptes d'organisation | oui | impossible pour un particulier |
| [Connecteur MCP d'IBKR](https://www.interactivebrokers.com/en/general/about/mediaRelations/7-28-26.php) (annonce du 28 juillet 2026) | connexion sur la page d'IBKR, pour un compte ; Vigie devrait devenir client MCP | prépare des ordres à valider chez IBKR ; un mode autonome existe | écarté : pas d'accès en lecture seule trouvé. Vu dans un résumé de recherche, à vérifier |

Flex ne donne pas de cours en direct : ils viennent de Yahoo. Il a deux types de rapports : l'**activité** (tout : positions, opérations, espèces), mise à jour une fois par jour après la clôture, et les **confirmations de transactions**, qui donneraient les achats et ventes du jour en 5 à 10 minutes (à vérifier).

## 2. Ce qu'on sait, et avec quelle certitude

| Fait | Certitude |
|---|---|
| Deux appels `GET` : `SendRequest` (jeton, numéro de requête) rend un code, `GetStatement` (jeton, code) rend le XML. Hôte `ndcdyn.interactivebrokers.com`, chemin `/AccountManagement/FlexWebService/`, `v=3`, en-tête `User-Agent` obligatoire | lu chez IBKR |
| Jeton créé dans Reports > Flex Queries > Flex Web Configuration ; durée de 6 heures par défaut, réglable ; restriction possible à une adresse IP ; un nouveau jeton annule l'ancien | lu chez IBKR |
| Au plus 1 appel par seconde et 10 par minute pour un jeton (erreur 1018). 1019 : rapport en préparation, réessayer. 1012 : jeton expiré. 1013 : adresse IP refusée. 1015 : jeton invalide | lu chez IBKR |
| Sections Open Positions, Trades et Cash Transactions, avec `ISIN`, `Conid`, `ListingExchange`, `Currency`, `FXRateToBase`, `IBCommission`, `Taxes` | lu chez IBKR (noms affichés ; les noms des attributs XML restent à relever) |
| Rapport d'activité mis à jour une fois par jour | résumé de recherche de la documentation IBKR, page non ouverte |
| Confirmations de transactions disponibles en 5 à 10 minutes ; le service n'est pas fait pour être interrogé en boucle | [résumé de recherche](https://www.interactivebrokers.com/docs/web-api/web-api-v-1-0-documentation/flex-web-service), **à vérifier sur un vrai compte** |
| 365 jours au plus par rapport ; environ 4 années passées téléchargeables | sites tiers, **à vérifier** |
| Durée maximale du jeton (on lit « 1 an ») | sites tiers, **à vérifier** |
| IBKR Irlande propose le PEA aux résidents français | résumé de recherche de la page IBKR, page non ouverte |
| Liste des types de `Cash Transactions` (dividende, retenue, dépôt, intérêts, frais) | **pas trouvée** : à relever sur un vrai fichier |

Sources : [Flex Web Service v3](https://www.ibkrguides.com/complianceportal/complianceportal/flexweb3.htm), [codes d'erreur](https://www.ibkrguides.com/clientportal/performanceandstatements/flex3error.htm), [requête Flex d'activité](https://www.ibkrguides.com/clientportal/performanceandstatements/activityflex.htm), [positions](https://www.ibkrguides.com/reportingreference/reportguide/open%20positionsfq.htm), [opérations](https://www.ibkrguides.com/reportingreference/reportguide/tradesfq.htm), [espèces](https://www.ibkrguides.com/reportingreference/reportguide/cash%20transactionsfq.htm).

## 3. Ce que Vigie a déjà

| Déjà là | Ce qu'IBKR en fait |
|---|---|
| Courtier au comptant lu dans un fichier : aperçu, import en une transaction, réimport sans doublon, retrait, bandeau de fraîcheur (PLAN-11) | Repris tel quel |
| Pages séparées par connexion, un onglet par courtier (PLAN-11, PLAN-12) | Un onglet de plus, sans code d'écran propre |
| `file_imports`, `market_daily_close`, `local_watchlist`, secrets `<connexion>.<nom>` | **Aucune migration** prévue |
| Cours par Yahoo et taux de la BCE (`sync/quotes.rs`) | Il manque la traduction des places d'IBKR (`NASDAQ`, `SBF`, `IBIS`, `AEB`…) vers les symboles Yahoo : `yahoo_symbol` ne connaît que les suffixes de XTB |
| `quick-xml` et `reqwest` | Aucune dépendance nouvelle |

Ce qui est écrit pour XTB seulement, et qu'il faudra généraliser : `views/imports.rs` et `xtb/import.rs` nomment `XTB_CONNECTION`.

## 4. Les difficultés

1. **Devises.** Un compte IBKR est souvent en plusieurs devises. Vigie garde les montants en euros : chaque ligne porte le taux vers la devise de base (`FXRateToBase`), donc un compte **de base EUR** se convertit sans autre source. Une base autre que l'euro est refusée, comme chez XTB. Une commission dans une troisième devise est à traiter à part.
2. **Marge et dérivés.** IBKR mêle actions, ETF, options, futures, CFD et change. Cette étape ne lit que les **actions et ETF détenus à l'achat**. Le reste est laissé de côté et compté dans l'aperçu (comme les CFD de XTB). Les conversions de devises ne changent aucune position ; leurs gains de change ne sont pas calculés, et la page le dit.
3. **Historique.** Un rapport couvre au plus un an (à vérifier). Le premier import demande un fichier par année depuis l'ouverture ; le jeton complète ensuite. Un trou ou un début manquant se voit à l'écart entre les quantités rejouées et les positions : il est montré avant l'ajout.
4. **Dividendes.** La retenue à la source est une ligne séparée du dividende, parfois corrigée plus tard par une ligne négative. Il faut les rapprocher par titre et par date, sans rien inventer.
5. **Divisions et opérations sur titres.** Elles sont dans une section à part (Corporate Actions). Une opération non reconnue fait refuser le fichier.
6. **Secret dans l'adresse.** Le jeton passe dans l'adresse des deux appels : aucune adresse ne doit être écrite au journal ni dans un message d'erreur.

## 5. Décisions proposées

- **D1** — Un courtier `IBKR`, famille `CASH`, cours de Yahoo. Accès `FILE_IMPORT` au palier 1 ; `OFFICIAL_API` quand le jeton arrive, l'import de fichier restant possible.
- **D2** — Un seul lecteur XML pour le fichier déposé et la réponse du service.
- **D3** — La requête Flex à créer est décrite pas à pas dans l'écran : sections et champs nécessaires, rien de plus (ni nom, ni adresse du titulaire).
- **D4** — Refus du fichier entier au moindre doute, comme D3 de PLAN-11.
- **D5** — L'ISIN du fichier est gardé ; la place cotée en euros reste préférée pour les cours.
- **D6** — Secrets `ibkr.token` et `ibkr.query`. « Se déconnecter » les efface et garde les données.
- **D7** — Activité : lue une fois par jour. Confirmations : au plus toutes les 15 minutes, fenêtre visible (rythme à confirmer au lot 125). Les deux à la demande aussi. L'hôte est fixé dans le code : l'adresse rendue par IBKR dans sa réponse n'est pas suivie.
- **D8** — Jeton expiré : l'onglet dit qu'il faut en créer un nouveau ; rien n'est effacé.
- **D9** — Liste autorisée de deux chemins, vérifiée par test.
- **D10** — Un compte jamais vu demande CTO ou PEA, comme D11 de PLAN-11.
- **D11** — Une opération venue d'une confirmation est **provisoire** : le rapport d'activité du lendemain la remplace, sans doublon. Sans identifiant commun aux deux, les confirmations ne sont pas lues.

## 6. Les lots

Réécrits le 22 décembre 2026, à la demande de l'utilisateur : **le jeton d'abord, IB Gateway en option**. Chaque palier se livre seul.

### Palier 1 — le fichier

Le jeton en dépend : il rapporte le même fichier.

| Lot | Contenu | Vérifié quand | Arrêt et retour vers l'utilisateur |
|---|---|---|---|
| 125 | Lire de vrais rapports, hors du dépôt : activité et confirmations. Relever dans `docs/ibkr.md` sections, attributs, types d'espèces, taux, identifiants ; mesurer le délai d'apparition d'un achat du jour. Échantillons inventés | `docs/ibkr.md` répond à chaque « à vérifier » du § 2 qui touche les fichiers | taux, ISIN ou identifiant d'opération manquants ; ou achat du jour absent des confirmations le jour même |
| 126 | Lecteur XML des deux rapports vers `BrokerOperation` et `BrokerPosition`, fonctions pures | un test par échantillon, refus compris | |
| 127 | Import généralisé (XTB et IBKR), requête à créer expliquée dans l'écran, aperçu, réimport, retrait, fichiers de plusieurs années | cloisonnement ; photographie XTB identique | |
| 128 | Cours : places d'IBKR vers Yahoo | valeur et courbes sur les échantillons ; « — » sans cours | |
| 129 | Livraison : photographie IBKR, recette, `connecteurs.md`, `NOUVEAUTES.md` | recette avec le vrai fichier de l'utilisateur | |

### Palier 2 — le jeton

| Lot | Contenu | Vérifié quand |
|---|---|---|
| 130 | Appels `SendRequest` et `GetStatement`, attente du rapport, quotas, erreurs, faux serveur, liste autorisée | aucune adresse ni jeton au journal ; un chemin hors liste fait échouer le test |
| 131 | Formulaire (jeton, numéros des deux requêtes), coffre, lecture quotidienne de l'activité, rattrapage, jeton expiré, « Se déconnecter » | un essai avec le jeton que l'utilisateur saisit lui-même |
| 132 | Confirmations dans la journée : opérations provisoires, puis remplacées (D11) | un achat du jour apparaît, puis reste unique le lendemain |
| 133 | Livraison | recette et mesures |

### Palier 3 — IB Gateway, en option

Décidé après un essai du palier 2 : seulement si les quelques minutes de délai, ou le rythme de 15 minutes, ne conviennent pas. L'historique reste lu par Flex.

| Lot | Contenu | Arrêt et retour vers l'utilisateur |
|---|---|---|
| 134 | Essai sur un vrai IB Gateway : positions, gains, exécutions du jour, second identifiant, tenue du réglage « Read Only » après redémarrage, choix d'une bibliothèque Rust | « Read Only » ne tient pas ; ou les identifiants d'exécution ne se rapprochent pas de ceux de Flex |
| 135 | Connecteur en lecture seule et liste autorisée des messages | |
| 136 | État dans l'onglet (relié, à reconnecter), positions et exécutions en direct, sans doublon avec Flex | |
| 137 | Livraison | |

Les numéros de version et de migration sont pris à la livraison : la partie B de PLAN-12 vise aussi la 0.15.0 et la v12. Les § 0 de PLAN-11 s'appliquent : sur `main`, aucune donnée personnelle dans le dépôt, les chiffres des autres courtiers ne changent pas.

## 7. Ce qu'il faut de l'utilisateur

1. Un compte IBKR, et deux fichiers Flex XML posés **hors du dépôt** : l'activité sur un an (avec si possible un achat, une vente, un dividende étranger) et les confirmations d'un jour où il a passé un ordre, avec l'heure de l'ordre.
2. Dire si le compte est un CTO, un PEA ou les deux, et s'il contient des options, futures ou CFD.
3. Pour le palier 2 : créer lui-même le jeton et le saisir dans Vigie.
4. Trancher : page Projection pour IBKR, ou non comme pour XTB.

## 8. Pourquoi cet ordre : suivre dans la journée

Une mise à jour du compte une fois par jour ne convenait pas à l'utilisateur, qui veut suivre. Les confirmations de transactions (lot 132) répondent à cela sans rien installer, si le lot 125 les confirme.

| Voie | Frais dans la journée | À la charge de l'utilisateur | Lecture seule |
|---|---|---|---|
| Flex + cours Yahoo de Vigie | valeur et gains ; achats et ventes du jour après quelques minutes (à vérifier) | un jeton à renouveler | par IBKR |
| **IB Gateway (API de TWS)** | positions, gains et opérations du jour | IB Gateway installé, ouvert et connecté sur le poste | réglage « Read-Only API », actif par défaut, plus notre liste autorisée |
| Client Portal Gateway | positions et cours | programme Java ; connexion au moins chaque jour (session de 24 h au plus, coupée après environ 6 minutes sans appel) | aucun réglage trouvé |
| Connecteur MCP | non établi | non établi ; pages IBKR refusées à la lecture | aucun accès en lecture seule trouvé |

IB Gateway, ce qu'on sait :

- « Read Only » est actif par défaut ([réglages de l'API](https://interactivebrokers.github.io/tws-api/initial_setup.html), page marquée obsolète). Vu dans un ticket GitHub : un réglage qui peut revenir après un redémarrage automatique, à contrôler.
- Redémarrage quotidien automatique, et mot de passe à ressaisir chaque semaine (même page).
- Une seule session de courtage par identifiant ([FAQ](https://www.interactivebrokers.com/docs/web-api/authentication/faq), résumé de recherche) : ouvrir TWS ou l'application mobile avec le même identifiant peut couper Vigie. Un second identifiant est la parade habituelle, à vérifier.
- Sans abonnement aux données de marché, les cours d'IBKR sont différés de 10 à 20 minutes là où ils existent. Vigie garde Yahoo pour les cours.
- **Pas d'historique** : IB Gateway ne rend que les exécutions du jour, depuis minuit (7 jours avec TWS réglé pour) ([documentation](https://www.interactivebrokers.com/docs/tws-api/doc/order-management/execution-details/introduction), résumé de recherche). Le fichier Flex reste nécessaire au premier import, puis pour combler tout jour où Vigie n'était pas reliée.

### Client Portal Gateway, en détail

Sources tierces pour l'essentiel : les pages d'IBKR ont refusé la lecture ([client en lecture seule](https://github.com/jussirantala/harbour-ibkr-portfolio), [IBeam](https://github.com/Voyz/ibeam), [client R](https://cloud.r-project.org/web/packages/ibkrcp/vignettes/ibkrcp.html)). Tout est à vérifier sur un vrai compte.

- **Installation** : Java (17 ou plus selon un projet tiers), l'archive `clientportal.gw.zip` d'IBKR, à lancer sur le même poste.
- **Connexion** : une page locale, `https://localhost:5000`, au certificat auto-signé (le navigateur avertit ; la clé livrée est publique, il vaut mieux en créer une). Identifiant, mot de passe et double facteur, saisis dans le navigateur et jamais dans Vigie. Les clés d'accès (passkeys) ne sont pas prises en charge.
- **Expiration** : rien ne rouvre la page tout seul. Vigie le verrait (`/iserver/auth/status`) et proposerait un bouton qui l'ouvre.
- **Durée** : environ une journée au plus ; coupée après 5 à 6 minutes sans appel (Vigie enverrait `/tickle` chaque minute, donc Vigie fermée ou poste en veille : reconnexion probable) ; coupée aussi quand le même identifiant se connecte ailleurs.
- **Lectures** : comptes, résumé, positions (`/portfolio/{compte}/positions/{page}`), gains (`/iserver/account/pnl/partitioned`), exécutions des 7 derniers jours au plus (`/iserver/account/trades`), cours (`/iserver/marketdata/snapshot`, abonnement requis pour le direct).
- **Lecture seule** : aucun réglage trouvé. La session peut passer des ordres ; seule notre liste autorisée l'empêcherait.
- **Connexion automatisée** (IBeam) : écartée, elle demande de confier le mot de passe à un programme.

Verdict : rien de plus qu'IB Gateway pour Vigie, avec une reconnexion plus fréquente et sans réglage de lecture seule. Troisième choix.
