# Correspondances Trade Republic, étape 2

Relevé du 2026-11-30 (`cargo run --bin tr_discovery -- etape2`, une seule fois), à partir des fichiers de `tr-samples/` : `stockDetails-fr.json` (TotalEnergies), `stockDetails-us.json` (Tesla), `stockDetails-etf.json` (un ETC adossé à un métal), `stockDetails-crypto.json` (une crypto-monnaie), `neonNews-fr.json`, `neonNews-us.json`, `instrument-etf.json`.

**Provisoirement validé** : le relevé a été fait en l'absence de l'utilisateur (PLAN-2 § 0 bis, point 3). Il doit être relu par l'utilisateur à son retour.

Notation : `a[].b` désigne le champ `b` de chaque élément de la liste `a`. Les nombres notés « texte » arrivent entre guillemets (`"0.190000"`), les autres sont de vrais nombres JSON. Un champ présent mais `null` est noté « `null` dans l'échantillon ».

Les deux demandes sont acceptées (aucune réponse `E`). `stockDetails` répond pour toutes les valeurs ; sa réponse est **vide** (tous les champs à `null`, `[]` ou `""`) pour un ETF et pour une crypto.

## Fiche détaillée : société

Source : `stockDetails-fr.json` et `stockDetails-us.json`, objet `company`. Pour un titre sans données (ETF, crypto), tous ces champs valent `null`.

| Donnée | Chemin | Type | Remarque |
|---|---|---|---|
| Description | `company.description` | texte | `null` pour Tesla ; présent pour TotalEnergies (en français) |
| Capitalisation | `company.marketCapSnapshot` | nombre | devise : `company.marketCapCurrency` (`EUR`). Le même chiffre existe dans la fiche `instrument` : `marketCap.value` (texte) |
| PER | `company.peRatioSnapshot` | nombre | |
| Rendement du dividende | **absent** de `company` : `company.dividendYieldSnapshot` vaut `null` pour les deux échantillons | | À la place : `aggregatedDividends[].yieldValue` (nombre, fraction : `0.05826` = 5,826 %), une entrée par année (`periodStartDate`), l'année en cours est marquée `projected` = `true`. Valeur retenue : celle de la dernière année dont `projected` = `false` |
| Bénéfice par action | `company.eps` | nombre | devise : `company.epsCurrency` |
| Bêta | `company.beta` | nombre | |
| Effectif | `company.employeeCount` | nombre entier | |
| Introduction en bourse | `company.ipoDate` de la fiche **`instrument`** (`instrument-fr.json`, etc.) | nombre, millisecondes depuis 1970 | `117849600000` pour TotalEnergies ; `null` pour une crypto ; absent de `stockDetails` |
| Siège | **absent** | | `company.countryCode` ne donne que le pays (déjà dans la ligne de description de la fiche) ; pas de ville |

Autres champs de `company` présents, non utilisés : `ceoName`, `cfoName`, `cooName`, `countryCode`, `dailyCloseYearSD`, `earningsCall`, `name`, `pbRatioSnapshot`, `tickerSymbol`, `yearFounded`.

## Fiche détaillée : analystes

Source : `analystRating`. Présent pour TotalEnergies et Tesla ; pour un ETF et une crypto, `recommendations` et `targetPrice` valent `null`.

| Donnée | Chemin | Type |
|---|---|---|
| Avis | `analystRating.recommendations.{buy, hold, outperform, sell, underperform}` | nombres entiers (5 catégories) |
| Objectif moyen | `analystRating.targetPrice.average` | nombre, devise `analystRating.targetPrice.averageCurrency` (`EUR`) |
| Objectif haut | `analystRating.targetPrice.high` | nombre, `highCurrency` |
| Objectif bas | `analystRating.targetPrice.low` | nombre, `lowCurrency` |

Regroupement en 3 catégories (5 relevées) :
- Achat = `buy` + `outperform` ;
- Conserver = `hold` ;
- Vente = `sell` + `underperform`.

Exemple : TotalEnergies, 9 + 8 = 17 Achat, 6 Conserver, 0 Vente.

## Fiche détaillée : agenda

Source : `events[]` (événements à venir, ordre chronologique) et `pastEvents[]` (passés, 77 pour TotalEnergies ; non utilisés).

| Donnée | Chemin | Type |
|---|---|---|
| Date | `events[].timestamp` | nombre, millisecondes depuis 1970 |
| Libellé | `events[].title` (ex. `Dividendes`, `Communiqué financier`, `Présentation des analystes`, `Assemblée générale annuelle`) | texte |
| Phrase complète | `events[].description` | texte (ex. « Le 31 déc. 2026 TotalEnergies SE sera négocié ex-dividende. ») |
| Genre | `events[].type` : `DIVIDEND`, `EARNINGS_RELEASE`, `ANALYST_CALL`, `ANNUAL_GENERAL_MEETING`, `EARNINGS_CALL` | texte |

Dividendes à venir :
- dans un événement `DIVIDEND` : `events[].dividend` ; pour le prochain, aussi `expectedDividend` (même forme) ;
- `dividend.exDate` (détachement), `dividend.paymentDate` (paiement), `dividend.recordDate`, au format texte `AAAA-MM-JJ` ; `dividend.amount` (nombre) et `dividend.amountCurrency` ;
- `dividends[]` : les dividendes passés, même forme (5 pour TotalEnergies) ; `dividendFrequency` : `quarterly` ; `totalDivendendCount` (sic) : nombre total.

Pour Tesla : `events` contient 5 événements sans dividende ; `dividends` est `[]` et `expectedDividend` vaut `null`.

## Fonds (ETF)

`stockDetails-etf.json` est vide : tout vient de la fiche `instrument` (`instrument-etf.json`, objet `fundInfo`).

| Donnée | Chemin | Type | Valeur observée |
|---|---|---|---|
| Frais annuels | `fundInfo.ter` | texte, en % | `"0.190000"` |
| Encours | `marketCap.value` (devise `marketCap.currencyId`) | texte | `"808928966.87"` EUR. Le sens exact (encours du fonds ou capitalisation de la ligne) n'est pas précisé par Trade Republic |
| Réplication | `fundInfo.method` | texte | `physical` (autres valeurs attendues : `synthetic`, non observées) |
| Distribution ou capitalisation | `fundInfo.useOfProfits` ; libellé en français : `fundInfo.useOfProfitsDisplayName` | texte | `accumulating` / `Accumulatif` |
| Nombre de lignes | **absent** | | |
| Date de création | `fundInfo.launchDate` | texte `AAAA-MM-JJ` | `"2011-04-13"` |

Autres champs de `fundInfo`, non utilisés : `category`, `complex`, `currency`, `domicile`, `index`, `legalFormType`, `ucits`, `underlyingClass`.

Le produit relevé est un ETC adossé à un métal (`typeId` = `fund`) : les ETF ordinaires n'ont pas été relevés. Les chemins ci-dessus sont ceux de `fundInfo`, commun à tous les `fund`.

## Crypto

`stockDetails` sur une crypto-monnaie : réponse **acceptée mais vide** (`isin` = `""`, tous les champs à `null`, `[]`). Aucune donnée de société, d'analystes ni d'agenda pour une crypto.

Dans la fiche `instrument` d'une crypto : `company.ipoDate` = `null`, `marketCap.value` = `null`, `fundInfo` = `null`.

## Actualités

`neonNews` sur `FR0000120271` et sur `US88160R1014` : réponse **acceptée mais vide** (`[]`, une liste JSON sans élément) pour les deux titres.

La forme d'un élément n'a donc **pas pu être relevée**. Les seuls champs connus viennent de `ref/pytr/pytr/details.py` (non vérifiés sur une réponse réelle) :

| Donnée | Chemin | Type |
|---|---|---|
| Liste | la réponse elle-même (tableau) | |
| Identifiant | non relevé | |
| Date | `createdAt` (d'après pytr) | nombre, millisecondes depuis 1970 |
| Titre | `headline` (d'après pytr) | texte |
| Source | non relevé | |
| Lien | non relevé | |
| Résumé | non relevé | |

## Demandes refusées

Aucune. Les 7 demandes du relevé (`stockDetails` × 4, `neonNews` × 2, `instrument` × 1) ont reçu une réponse sans erreur.
