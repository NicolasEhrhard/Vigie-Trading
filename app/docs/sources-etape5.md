# Sources de l'étape 5

État au 14 décembre 2026. Trois niveaux de preuve (PLAN-5 § 0.6) : **mesurée** (réponse contrôlée), **relevée** (le dépôt en garde un exemple), **documentée** (seule la documentation a été lue). L'accès technique ne dit rien des droits : ils sont notés à part.

## 1. Attentes et résultats

| Champ | Origine | Niveau | Repli |
|---|---|---|---|
| Fin de la période à venir | Yahoo `earnings.earningsChart.currentPeriodEndDate.fmt` | relevée | Aucune : la date reste à l'agenda, sans calcul d'écart |
| BPA attendu | Yahoo `calendarEvents.earnings.earningsAverage.raw` | relevée | Import local |
| Chiffre d'affaires attendu | Yahoo `calendarEvents.earnings.revenueAverage.raw` | relevée | Import local |
| Date prévue, et si elle est estimée | Yahoo `earningsDate[0].raw`, `isEarningsDateEstimate` ; Trade Republic `stockDetails` | relevée | Import local |
| Devise des comptes | Yahoo `earnings.financialCurrency` | relevée | Import local |
| BPA et chiffre d'affaires publiés | Yahoo `earnings.earningsChart.quarterly` et `financialsChart.quarterly`, rapprochés par `fiscalQuarter` | relevée | Import local |
| BPA attendu d'un trimestre passé | Yahoo `earningsHistory` / `earningsChart` (historique fourni) | relevée | Marqué « historique fourni », jamais « observé avant publication » |
| Chiffre d'affaires attendu d'un trimestre passé | **aucune** : le champ disparaît quand Yahoo passe au trimestre suivant | relevée | Seule la mémoire locale ou un import le garde |
| Marges, flux de trésorerie | aucune source branchée | — | Saisie locale depuis le communiqué ; EDGAR plus tard |
| Perspectives de la direction | communiqué de l'émetteur | — | Saisie locale avec URL |
| Base comptable (ajusté ou GAAP) | non fournie par Yahoo | — | « base non précisée » ; la saisie et l'import la demandent |

La perte est reproduite par le test `a_new_answer_loses_the_revenue_that_was_expected` avec [deux réponses fictives](exemples/attentes-reponse-1.json).

## 2. Droits et décision par fournisseur

| Fournisseur | Accès | Coût | Stockage et affichage | Décision (14/12/2026) |
|---|---|---|---|---|
| Trade Republic | session du compte, non officiel | aucun | usage actuel du compte de l'utilisateur | Dates d'agenda, inchangé |
| Yahoo Finance | sans clé, non officiel | aucun | les [conditions](https://legal.yahoo.com/ie/fr/yahoo/terms/otos/index.html) encadrent la collecte automatisée ; **aucune autorisation d'archivage obtenue** | Collecte inchangée (mêmes appels, même fréquence). L'archivage des attentes est un réglage **désactivé par défaut**, à activer par l'utilisateur pour sa copie locale |
| Financial Modeling Prep | clé | offre à vérifier | non vérifié | **Non branché** : pas de compte créé, essai comparatif non fait |
| Alpha Vantage | clé | offre à vérifier | non vérifié | **Non branché** : mêmes raisons |
| SEC EDGAR | sans clé | aucun | données publiques, règles d'accès à respecter | Extension non faite à cette étape |
| Communiqués des émetteurs | saisie | aucun | chiffres cités avec leur lien | Saisie locale et import CSV |

L'essai comparatif du § 4.1 demande des clés, donc des comptes à créer : il reste à faire par l'utilisateur. Sans lui, le mode manuel est le mode garanti.

## 3. Import local

Fichier UTF-8, séparateur `;`, décimales au point, dates ISO. Exemple : [attentes.csv](exemples/attentes.csv). La date `observed_at` déclarée est gardée à part de la date d'import ; ces lignes s'affichent « importé ».

## 4. Radar : flux publics (mesurés le 14/12/2026, plus utilisés depuis le retrait du Radar)

Essais rejoués sans clé ni compte : Trésor américain, année 2026 (HTTP 200, Atom, 237 séances jusqu'au 11/12, une colonne `BC_1_5MONTH` en plus de l'étude, 0,4 s) ; BCE EUR/USD depuis le 1er novembre (HTTP 200, CSV, 2,7 s) ; BCE taux longs France et Allemagne depuis juin (HTTP 200, CSV, 2,1 s).

| Flux | Requête | Droits et mention | Cadence dans Vigie |
|---|---|---|---|
| Courbe US | XML annuel au premier chargement, puis mois précédent et mois courant | Données publiques du gouvernement américain ; source citée | Après un succès, pas avant 24 h |
| EUR/USD | `EXR/D.USD.EUR.SP00.A` depuis une date | [Politique de réutilisation du SEBC](https://www.ecb.europa.eu/stats/ecb_statistics/governance_and_quality_framework/html/usage_policy.en.html) : source citée, transformations signalées | idem |
| France, Allemagne 10 ans | `IRS/M.FR+DE.L.L40.CI.0000.EUR.N.Z` depuis un mois | idem ; séries **mensuelles** | idem |

Aucun flux n'est activé d'office : sans activation, aucun appel. Un document qui n'est pas celui attendu (page HTML, réponse tronquée, valeur hors bornes) n'écrit rien. 403 : pas de nouvel essai automatique avant 24 h ; 429 : le délai demandé est respecté, même au bouton.

## 5. Sources complémentaires (qualification du 14/12/2026)

Aucun essai payant, aucun compte créé. Sans droits établis, le lien officiel seul.

| Besoin | Candidat | Ce qui manque | Décision |
|---|---|---|---|
| VIX | Cboe, clôtures historiques | droits pour une application distribuée non établis | Lien seul |
| Crédit à haut rendement | ICE BofA via FRED | droits ICE, clé, restrictions de stockage FRED | Lien seul |
| Brent | EIA `RBRTE` | clé à créer par l'utilisateur ; délai de publication non mesuré | Lien seul ; connecteur possible plus tard |
| Or | LBMA | licence de l'indice | Lien seul |
| Taux nationaux quotidiens | Banque de France (TEC), BCE | pas deux séries quotidiennes comparables France et Allemagne autorisées | Mensuel conservé, libellé comme tel |

Calendriers : aucun fichier de dates livré avec l'application (aucune date non vérifiée) ; liens officiels et import CSV/ICS. L'ICS du BLS répondait 403 à l'étude : non contourné.

Import ICS : un lecteur réduit, écrit pour Vigie, plutôt qu'une dépendance. Il lit les lignes repliées, `UID`, `SEQUENCE`, `TZID` (dont `US-Eastern`), l'UTC, les journées entières et les annulations ; une récurrence est signalée et laissée de côté.

## 6. Compositions et cours passés

| Besoin | Origine | Droits | Décision |
|---|---|---|---|
| Composition d'un fonds | fichier importé par l'utilisateur (`isin;name;weight;nature;sector;issuer_id`) | à la charge de l'utilisateur ; gardé en local | Seule base du détail par société |
| Secteurs d'un fonds | Yahoo `topHoldings.sectorWeightings` (déjà collecté) | comme au § 2 | Estimation, jamais pour un fonds à swap |
| Cours 2008-2022 | cache des places déjà utilisées (Yahoo, Binance), complété à la demande | comme au § 2 | Aucune nouvelle source |

Aucun fichier de composition n'est livré avec l'application ni déposé dans le dépôt.
