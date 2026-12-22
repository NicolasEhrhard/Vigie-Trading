# Correspondances Yahoo Finance, étape 4

Relevé du 2026-12-03 (`cargo run --example yahoo_discovery`), à partir des fichiers de `yahoo-samples/` : `quoteSummary-TSLA.json`, `quoteSummary-TTE.PA.json`, `quoteSummary-AIR.PA.json`, `quoteSummary-TL0.DE.json` (cotation allemande d'une action américaine), `quoteSummary-EUNL.DE.json`, `quoteSummary-SXR8.DE.json`, `quoteSummary-CW8.PA.json` (ETF), `timeseries-TSLA.json`, `timeseries-TTE.PA.json`. Ce sont des données de marché publiques.

Notation : `a[].b` désigne le champ `b` de chaque élément de la liste `a`. Dans `quoteSummary`, `…` remplace `quoteSummary.result[0]`. Un nombre y arrive sous la forme `{ "raw": 0.5, "fmt": "0.5" }` : on lit `raw`. Une date est un nombre de secondes depuis 1970 dans `raw`, avec `"AAAA-MM-JJ"` dans `fmt`. **Une valeur manquante est un objet vide `{}`**, pas `null`.

## Accès

- Le jeton est **obtenu** : `GET https://fc.yahoo.com` répond 404 et dépose le cookie, puis `getcrumb` répond 200 avec le jeton.
- Les 9 demandes sont acceptées (HTTP 200). Les réponses à un symbole inconnu ou à un jeton périmé n'ont pas été observées.
- Le client des cours (`market/mod.rs`) ne garde **pas** les cookies, contrairement à ce que suppose `PLAN-4.md` § 4.1. Le lot 34 doit donner à Yahoo son propre client avec ses propres cookies, séparé de `AppState.http` qui porte ceux de Trade Republic.

## Résultats (§ 5.3)

Demande : `modules=earningsHistory,earnings,calendarEvents`.

### Résultats publiés (4 derniers trimestres)

| Donnée | Chemin | Type, unité | Exemple (`TSLA`) |
|---|---|---|---|
| Date de publication | `….earnings.earningsChart.quarterly[].reportedDate.raw` | secondes | `1792615302` (2026-10-21) |
| Fin du trimestre | `….earnings.earningsChart.quarterly[].periodEndDate.fmt` | texte `AAAA-MM-JJ` | `"2026-09-30"` |
| BPA publié | `….earnings.earningsChart.quarterly[].actual.raw` | nombre, devise par action | `0.48` |
| BPA attendu | `….earnings.earningsChart.quarterly[].estimate.raw` | nombre | `0.45114` |
| Chiffre d'affaires | `….earnings.financialsChart.quarterly[].revenue.raw` | nombre entier, unités de la devise | `28046000000` |
| Rapprochement des deux listes | champ `fiscalQuarter`, présent dans les deux | texte | `"3Q2026"` |
| Chiffre d'affaires attendu | **absent** pour les trimestres publiés | | |
| Devise des comptes | `….earnings.financialCurrency` | texte | `"USD"` (aussi pour `TTE.PA` ; `"EUR"` pour `AIR.PA`) |

`….earningsHistory.history[]` donne les mêmes BPA (`epsActual.raw`, `epsEstimate.raw`), la fin de trimestre (`quarter.fmt`) et la devise (`currency`, égale à `financialCurrency` dans les trois échantillons), sans la date de publication. Il sert de secours si `earningsChart.quarterly` est vide.

Le BPA est celui des analystes (`defaultMethodology` = `"nongaap"`, donc ajusté) : il peut différer de `company.eps` de Trade Republic.

### Prochaine publication

| Donnée | Chemin | Type, unité | Exemple (`TSLA`) |
|---|---|---|---|
| Date | `….calendarEvents.earnings.earningsDate[0].raw` | secondes | `1801083600` (2027-01-27) |
| Date seulement estimée | `….calendarEvents.earnings.isEarningsDateEstimate` | booléen | `false` |
| Fin du trimestre | `….earnings.earningsChart.currentPeriodEndDate.fmt` | texte | `"2026-12-31"` |
| BPA attendu | `….calendarEvents.earnings.earningsAverage.raw` | nombre | `0.50473` (`{}` pour `TL0.DE`) |
| Chiffre d'affaires attendu | `….calendarEvents.earnings.revenueAverage.raw` | nombre entier | `29097152960` |

`calendarEvents.earnings.earningsCallDate[]` est la date de la **dernière** conférence : non utilisée.

### Champs de `EarningsEvent`

| Champ | D'où il vient |
|---|---|
| `day` | Trade Republic (voir plus bas) ; sinon `reportedDate` ou `earningsDate[0]`, ramenés au jour de Paris |
| `upcoming` | calculé à partir de `day` |
| `period` | calculé à partir de la fin du trimestre |
| `eps`, `eps_estimate`, `revenue` | tableaux ci-dessus |
| `revenue_estimate` | `revenueAverage`, pour la prochaine publication seulement |
| `currency` | `earnings.financialCurrency` |
| `reaction_pct` | calculé à partir des bougies par jour |

### Dates et dividendes : Trade Republic

Relevés dans `tr-samples/stockDetails-fr.json` et `stockDetails-us.json`. `pastEvents[]` a la même forme que `events[]`.

| Donnée | Chemin | Type, unité | Exemple |
|---|---|---|---|
| Date de résultats | `events[]` / `pastEvents[]` avec `type` = `"EARNINGS_RELEASE"`, champ `timestamp` | millisecondes | `1802242800000` |
| Dividende, date | mêmes listes avec `type` = `"DIVIDEND"`, champ `timestamp` | millisecondes | `1798718400000` |
| Dividende, montant par action | `dividend.amount`, devise `dividend.amountCurrency` | nombre | `0.9`, `"EUR"` |
| Dividende, détachement et paiement (utile au lot 37) | `dividend.exDate`, `dividend.paymentDate` | texte `AAAA-MM-JJ` | `"2026-12-31"`, `"2027-01-05"` |

La prochaine publication de Tesla est datée du 26 janvier 2027 par Trade Republic et du 27 par Yahoo : l'écart d'un jour entre bien dans les 7 jours du § 5.3. Les dividendes ne viennent pas de Yahoo (`calendarEvents.dividendDate` est vide partout).

## Intérieur des ETF (§ 5.6)

Demande : `modules=topHoldings,fundProfile`.

| Donnée | Chemin | Type, unité | Exemple (`EUNL.DE`) |
|---|---|---|---|
| 10 premières lignes | `….topHoldings.holdings[]` | liste, 10 éléments, du plus lourd au plus léger | |
| Symbole d'une ligne | `….topHoldings.holdings[].symbol` | symbole Yahoo de la cotation d'origine | `"AAPL"` |
| Nom | `….topHoldings.holdings[].holdingName` | texte, en anglais | `"Apple Inc"` |
| Poids | `….topHoldings.holdings[].holdingPercent.raw` | **fraction** du fonds | `0.056238998` (5,62 %) |
| Secteurs | `….topHoldings.sectorWeightings[]` | liste de 11 objets à **une seule clé** (la clé du § 5.6) | `{ "technology": { "raw": 0.306 } }` |
| Poids d'un secteur | `….topHoldings.sectorWeightings[].<clé>.raw` | fraction ; la somme fait 1,000 dans les trois échantillons | `0.306` (30,6 %) |
| Part en actions | `….topHoldings.stockPosition.raw` (aussi `bondPosition`, `cashPosition`, `preferredPosition`, `convertiblePosition`, `otherPosition`) | fraction | `0.995` |

| ETF | Lignes | Poids des lignes | Secteurs |
|---|---|---|---|
| `EUNL.DE` | 10 | 26,5 % | 11 |
| `SXR8.DE` | 10 | 37,3 % | 11 |
| `CW8.PA` (réplication synthétique) | **0** | | 11 |

La somme des secteurs vaut 1 même quand `stockPosition` est sous 100 % : elle ne montre pas le reste. Pour le « reste » du § 5.6 (liquidités, obligations), partir de `stockPosition`.

`fundProfile` n'apporte rien au § 5.6. Il contient des frais (`feesExpensesInvestment.annualReportExpenseRatio`), non utilisés : le TER vient de Trade Republic.

**Répartition par pays : absente.** Aucune réponse ne contient de champ sur les pays ou les zones géographiques. Les ETF restent « ETF (plusieurs pays) ».

## Secteur d'une société

Ajouté le 2026-12-04. Module `assetProfile`, demandé avec les résultats. Chemin : `….assetProfile.sector`, texte en anglais, dans le même classement que les secteurs des ETF (`"Consumer Cyclical"` pour `TSLA` et `TL0.DE`, `"Energy"` pour `TTE.PA`, `"Industrials"` pour `AIR.PA`). Les relevés de `yahoo-samples/` datent d'avant et ne le contiennent pas.

## Choix du symbole

On essaie les symboles de `chart_sources` de source `YAHOO`, par `rank`, avec 300 ms entre deux demandes. Le rang 0 est la place du pays de l'ISIN quand elle est connue (`market/resolver.rs`) : une action américaine est donc demandée sous son symbole américain d'abord.

- **Action** : retenir le premier symbole dont `earningsHistory.history` n'est pas vide. Des modules présents ne suffisent pas : `TL0.DE` répond avec un chiffre d'affaires et un calendrier, mais sans aucun BPA.
- **ETF** : retenir le premier dont `topHoldings.holdings` n'est pas vide ; à défaut, le premier dont `sectorWeightings` n'est pas vide.
- **Aucun** : garder la réponse du premier symbole, pour ne pas redemander avant 24 heures.

Le symbole retenu est celui de la ligne de `market_documents` ; il est redemandé seul les fois suivantes.

## Séries sans jeton (secours)

`timeseries.result[]` : un objet par série, nommée dans `meta.type[0]`.

| Donnée | Chemin | Type, unité | Exemple (`TSLA`) |
|---|---|---|---|
| Fin du trimestre | `….quarterlyTotalRevenue[].asOfDate` | texte | `"2026-09-30"` |
| Chiffre d'affaires | `….quarterlyTotalRevenue[].reportedValue.raw` | nombre | `28046000000` |
| Devise | `….quarterlyTotalRevenue[].currencyCode` | texte | `"USD"` |
| BPA publié | **absent** : la série `quarterlyDilutedEPS` revient sans aucune valeur pour `TSLA` et `TTE.PA` | | |

Le secours donne donc 5 trimestres de chiffre d'affaires, sans BPA, sans attendu et sans date de publication. Il ne remplace pas `quoteSummary`.

## Ce qui manque

- Le chiffre d'affaires **attendu** d'un trimestre déjà publié : la ligne « attendu » du chiffre d'affaires n'existe que pour la prochaine publication.
- Les résultats de plus de 4 trimestres : les bulles plus anciennes n'ont que la date de Trade Republic.
- Le BPA par le secours sans jeton.
- Les lignes des ETF synthétiques (`CW8.PA`).
- La répartition par pays des ETF.
- Non vérifié : un exercice décalé (les trois entreprises relevées suivent l'année civile) et les lignes d'ETF hors des États-Unis.
- Le chiffre d'affaires peut différer un peu d'une source à l'autre (`TTE.PA`, T3 2026 : 61,6 Md$ dans `quoteSummary`, 61,9 Md$ dans les séries). On garde `quoteSummary`.

## Recherche par critères (Screener)

Relevé du 2026-12-21. `POST /v1/finance/screener?crumb=…&useRecordsResponse=true`, avec le cookie et le jeton de `quoteSummary`. `includeFields` choisit les champs rendus dans `finance.result[0].records[]` ; un nom inconnu fait échouer toute la demande (`currency`, par exemple). 250 lignes par réponse, `offset` pour la suite. Exemple : `yahoo-samples/screener-PAR.json`.

| Donnée | Champ demandé | Champ rendu |
|---|---|---|
| Marge nette, % | `netincomemargin.lasttwelvemonths` | `netIncomeMarginPercentLtm` |
| Chiffre d'affaires sur un an, % | `totalrevenues1yrgrowth.lasttwelvemonths` | `totalRevenue1YrGrowthPercentLtm` |
| Bénéfice par action sur un an, % | `epsgrowth.lasttwelvemonths` | `epsGrowthPercentLtm` |
| Dette nette / EBITDA | `netdebtebitda.lasttwelvemonths` | `netDebtEbitdaLtm` (absent pour les banques ; signe inversé quand `ebitdaLtm` est négatif) |
| PER | `peratio.lasttwelvemonths` | `peRatioLtm` (absent en cas de perte) |
| Dividende, % | `forward_dividend_yield` | `forwardDividendYieldPercent` |
| Années de hausse du dividende | `consecutive_years_of_dividend_growth_count` | `consecutiveYearsOfDividendGrowthCount` |

À savoir : des obligations sont mêlées aux actions (sans `sector` ni volume) ; Francfort, Zurich et Londres recopient des actions étrangères ; Londres compte en pence, capitalisation comprise. Absents : le pays du siège (donc l'éligibilité au PEA) et l'ISIN.
