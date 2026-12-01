# Correspondances Trade Republic

Relevé du 2026-11-30, à partir des fichiers de `tr-samples/`. **Validé par l'utilisateur le 2026-11-30.**

Notation : `a[].b` désigne le champ `b` de chaque élément de la liste `a`. Les nombres indiqués « texte » arrivent entre guillemets (`"10.9187"`).

## Comptes

Source : `accountPairs.json`.

| Compte | Reconnaissance | `accounts.id` |
|---|---|---|
| PEA | `accounts[].productType` = `TAX_WRAPPER` | `accounts[].securitiesAccountNumber` |
| CTO | `accounts[].productType` = `DEFAULT` | `accounts[].securitiesAccountNumber` |
| Crypto | pas de compte séparé : positions de la catégorie `cryptos` du compte `DEFAULT` | `CRYPTO` |

- Numéro du compte espèces : `accounts[].cashAccountNumber` (non utilisé).
- Dans l'export des opérations : `account_type` = `PEA` ou `DEFAULT` ; une ligne dont `asset_class` = `CRYPTO` va dans le compte Crypto.
- `relationships.json` ne sert pas à distinguer les comptes (une seule entrée, `relationshipType` = `SELF`).

## Positions

Source : `compactPortfolioByType-ACC1.json` (CTO et crypto) et `-ACC2.json` (PEA).

| Donnée | Chemin | Type |
|---|---|---|
| ISIN | `categories[].positions[].isin` | texte |
| Quantité | `categories[].positions[].netSize` | texte |
| Prix de revient | `categories[].positions[].averageBuyIn` | texte |
| Nom | `categories[].positions[].name` | texte |
| Type | `categories[].positions[].instrumentType` : `stock`, `fund`, `crypto` | texte |

Repérage des crypto : `categories[].categoryType` = `cryptos` (les autres titres sont dans `stocksAndETFs`).

## Fiche titre

Source : `instrument-fr.json`, `instrument-us.json`, `instrument-crypto.json`.

| Donnée | Chemin |
|---|---|
| Nom affiché | `shortName` (`name` est le libellé officiel, ex. `TOTALENERGIES SE  EO 2,50`) |
| Type | `typeId` : `stock` → `STOCK`, `fund` → `ETF`, `crypto` → `CRYPTO`, tout autre → `OTHER` |
| Place pour `ticker` | `exchangeIds[0]` (observé : `LSX` pour les actions, `BHS` pour la crypto) |
| Symbole (crypto) | `homeSymbol` (ex. `ETH`, d'où la paire Binance `ETHEUR`) |

`fund` regroupe les ETF et les produits adossés à un métal (ex. un ETC sur l'or).

## Éligibilité PEA

**Champ trouvé** dans la fiche titre : `productEligibilities.TAX_WRAPPER_FR.status`.

| Valeur | `pea_eligible` |
|---|---|
| `ELIGIBLE` | 1 |
| `NOT_ELIGIBLE` | 0 |
| champ absent (cas des crypto : `productEligibilities` = `{}`) | NULL |

La demande `instrumentSuitability` est refusée (`BAD_SUBSCRIPTION_TYPE`, « Unknown topic type: instrumentSuitability.31 »). Proposition : ne jamais l'envoyer à partir du lot 5, la fiche suffit.

## Cours en direct

Source : `ticker-fr.json`, `ticker-us.json`, `ticker-crypto.json`.

| Donnée | Chemin | Type |
|---|---|---|
| Dernier cours | `last.price` | texte |
| Heure du dernier cours | `last.time` | millisecondes UTC |
| Clôture de la veille | `pre.price` | texte |

Vérifié sur TotalEnergies : `pre.price` = 78,4, égal à la clôture du 27 novembre dans l'historique.

## Recherche

Demande qui a marché :

```json
{"type":"neonSearch","data":{"q":"total","page":1,"pageSize":20,"filter":[]}}
```

| Donnée | Chemin |
|---|---|
| Résultats | `results[]` (`resultCount` donne le total) |
| ISIN | `results[].isin` |
| Nom | `results[].name` |
| Type | `results[].instrumentType` : `stock`, `fund`, `crypto`, `derivative` (→ `OTHER`) |

La recherche ne donne ni le cours ni l'éligibilité PEA.

## Liste à surveiller

Source : `watchlist.json`, une liste à la racine. ISIN : `[].instrumentId`. Elle peut contenir aussi des titres détenus.

## Historique Trade Republic

Source : `aggregateHistoryLight.json` (protocole 34, `range` = `1y`).

| Donnée | Chemin | Type |
|---|---|---|
| Bougies | `aggregates[]` | une par jour (`resolution` = 86400000) |
| Heure | `aggregates[].time` | millisecondes UTC, minuit du jour |
| Clôture | `aggregates[].close` | texte |
| Ouverture, haut, bas | `aggregates[].open`, `.high`, `.low` | texte |
| Volume | `aggregates[].volume` | nombre |

253 points, du 1er décembre 2025 au 30 novembre 2026. La dernière bougie est celle du jour en cours.

**Limite :** la période « Sur 1 an » du § 6.4 a besoin, le 30 novembre 2026, de la clôture du 28 novembre 2025, qui n'est pas dans la réponse. À régler au lot 7.

## Opérations

**Source retenue : export CSV.** La chronologie (secours) n'est pas nécessaire.

- Demande qui a marché : `{"from":"2026-09-01","to":"2026-11-30"}`.
- Suivi : la demande renvoie `jobId` et `status` = `PENDING` ; le suivi passe à `COMPLETED`.
- Fichier : séparateur virgule, 188 lignes sur 90 jours.
- Période plus longue que 90 jours : pas encore essayée (à vérifier au lot 5, pour la première synchronisation).

| Donnée | Colonne |
|---|---|
| Identifiant | `transaction_id` |
| Date et heure | `datetime` (ISO, UTC) |
| Compte | `account_type`, `asset_class` (voir « Comptes ») |
| Type | `type` |
| ISIN | `symbol` pour les actions et fonds. Pour la crypto, `symbol` vaut `BTC`, `ETH`… et l'ISIN est dans `description` (vu sur les exécutions de plan ; à confirmer au lot 5, sinon retrouver par `homeSymbol`) |
| Quantité | `shares` (négative pour une vente : prendre la valeur absolue) |
| Prix | `price` |
| Montant hors frais | `amount` (négatif pour un achat) |
| Frais, impôts | `fee`, `tax` (négatifs, souvent vides) |
| Devise | `currency` (`EUR`) |

Autres colonnes : `date`, `category` (`TRADING` ou `CASH`), `name`, `original_amount`, `original_currency`, `fx_rate`, `description`, `counterparty_name`, `counterparty_iban`, `payment_reference`, `mcc_code`.

### Calcul du montant (§ 6.1, toujours positif)

| `kind` | `amount` enregistré | Vérification |
|---|---|---|
| `BUY` | −(`amount` + `fee` + `tax`) | Confirmé sur un achat (exemple rendu fictif) : 0,6 × 165,00 € = 99,00 € + 1,00 € de frais = 100,00 € au total |
| `SELL` | `amount` + `fee` + `tax` | Déduit des signes |
| `DIVIDEND` | `amount` + `tax` | **À confirmer** : le 9 septembre, 10,20 € et −3,77 € d'impôt, soit 6,43 € reçus ? |

`fee` et `tax` enregistrés : leur valeur absolue.

### Types rencontrés dans l'export

| `type` | Lignes | Observation | `kind` proposé |
|---|---|---|---|
| `BUY` | 93 | achats et plans d'épargne | `BUY` |
| `SELL` | 26 | ventes | `SELL` |
| `DIVIDEND` | 2 | dividendes | `DIVIDEND` |
| `INTEREST_PAYMENT` | 3 | intérêts des espèces | `IGNORE` |
| `CARD_TRANSACTION` | 1 | carte | `IGNORE` |
| `GIFT` | 1 | sortie d'espèces, sans titres | `IGNORE` |
| `REFERRAL` | 1 | entrée d'espèces, sans titres | `IGNORE` |
| `TRANSFER_IN` | 14 | espèces arrivant sur le PEA | `IGNORE` |
| `TRANSFER_OUT` | 14 | espèces quittant le compte principal | `IGNORE` |
| `TRANSFER_INBOUND` | 1 | virement reçu | `IGNORE` |
| `TRANSFER_INSTANT_INBOUND` | 32 | virement instantané reçu | `IGNORE` |

Un type inconnu suit la règle du § 6.1 (`IGNORE` et ligne dans `app_errors`).

### Type trouvé ensuite, validé le 2026-11-30

| `type` | Lignes | Observation | `kind` | `amount` |
|---|---|---|---|---|
| `FREE_RECEIPT` | 2 | titres reçus dans le PEA (transfert ou apport) : quantité sans prix ni montant | `BUY` | quantité × clôture Trade Republic du jour de réception, calculée à la lecture (à défaut, la plus ancienne clôture connue) |

### Types vus dans la chronologie (source non retenue)

`BANK_TRANSACTION_INCOMING`, `CARD_TRANSACTION`, `GIFTER_TRANSACTION`, `INTEREST_PAYOUT`, `PEA_DEPOSIT_DEBIT`, `PEA_SAVINGS_PLAN_PAY_IN`, `SPARE_CHANGE_AGGREGATE`, `SSP_CORPORATE_ACTION_CASH`, `TRADING_SAVINGSPLAN_EXECUTED`, `TRADING_TRADE_EXECUTED`.
