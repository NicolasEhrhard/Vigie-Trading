# Sources de l'étape 6

Relevé du 15 décembre 2026 (PLAN-6 § 4).

## Frais courants des fonds détenus

Ceux que Trade Republic donne déjà (`fundInfo.ter` du document « instrument »). Aucun nouvel appel réseau. Un fonds sans frais connus est affiché « frais inconnus » et reste hors du total.

## Catalogue d'équivalents (`src-tauri/data/etf-equivalents.json`)

- **Source** : fiches publiques justETF (`https://www.justetf.com/fr/etf-profile.html?isin=…`), une par fonds, lues le 15/12/2026, réponse HTTP 200 pour les 18 fiches demandées. L'adresse de chaque fiche est gardée dans le fichier.
- **Champs** : ISIN, nom, indice, frais courants, réplication, revenus, devise, éligibilité au PEA, domicile, date du relevé. Ce sont des faits publiés par les émetteurs et repris par justETF. Seules des données factuelles sont reprises, pas de texte ni de note.
- **Écartés** : FR0011869353 (Lyxor PEA Monde) parce que la fiche indique un fonds liquidé ou fusionné, et FR0013412020 (Amundi PEA Émergent ESG), qui suit un autre indice (MSCI EM ex-Egypt ESG Broad CTB Select) que celui de l'ETF émergent du catalogue.
- **Indices couverts** : MSCI World (6 fonds), S&P 500 (5), STOXX Europe 600 (2), MSCI ACWI (2), MSCI EM IMI (1).
- **Limite** : une ligne relevée il y a plus de 12 mois s'affiche « à vérifier ». Le relevé n'a pas été refait sur les documents d'informations clés (DIC) de chaque émetteur : avant une publication, en contrôler au moins les frais courants.
- **Reconnaissance du fonds détenu** : par son ISIN quand le catalogue le liste, sinon par le nom de l'indice que Trade Republic donne (`etfDetails.underlyingIndex`), mots comparés sans « Net », « Total Return », « EUR », « USD »…

## Rendements passés proposés pour un objectif

- Rendement annuel moyen du périmètre : le calcul du Bilan (dates de chaque achat, vente et dividende), à partir d'un an d'historique.
- Référence passive : cours journaliers de l'ETF iShares Core MSCI World (EUNL.DE, en euros) déjà en cache. Aucune requête n'est faite pour cela. Une période plus longue que l'historique disponible est refusée, pas raccourcie.
