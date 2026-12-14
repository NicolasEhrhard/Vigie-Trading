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
