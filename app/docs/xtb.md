# XTB : ce que contient l'export Excel (lot 105)

Document de l'étape 11 (PLAN-11). Relevé sur **un vrai export de l'utilisateur**, lu hors du dépôt : plusieurs centaines d'opérations sur huit mois, compte en euros. Rien de ce fichier n'est recopié ici. Les exemples et les fichiers de `docs/xtb-samples/` sont **inventés** (`node scripts/xtb-echantillons.mjs` les refabrique).

## Verdict

Les deux conditions d'arrêt du plan sont levées : **montants en euros** et **identifiant unique par opération** sont là. Les **positions ouvertes** y sont aussi, donc Vigie peut contrôler son calcul. Sur le vrai fichier :

- la somme des opérations en espèces est égale au total écrit par XTB ;
- les quantités rejouées depuis les achats et les ventes donnent exactement les positions ouvertes ;
- pour chaque position fermée au comptant, achats et ventes en espèces donnent le gain de la feuille des positions fermées, au centime.

## Le fichier

Nom : `<devise>_<compte>_<début>_<fin>.xlsx`. Trois feuilles. Le numéro de compte est écrit en tête de chacune : le nom du fichier ne sert à rien. Les en-têtes sont en anglais ; on ne sait pas si la langue du compte les change.

| Feuille | En-têtes | Lignes | Dernière ligne |
|---|---|---|---|
| `Closed Positions` | ligne 5 | une par fermeture | `Profit/loss` : totaux, à écarter |
| `Cash Operations` | ligne 5 | une par mouvement d'argent, du plus récent au plus ancien | `Total` : à écarter, sert de contrôle |
| `Open Positions` | ligne 9, après un résumé | une ligne de résumé par titre (`Type` vide), puis une par position (`Type` = `BUY`) | aucune |

Il faut chercher la ligne d'en-têtes par ses noms : le résumé de `Open Positions` peut changer de longueur.

- **Dates** : nombres Excel (jours depuis le 30/12/1899, base 1900), en **UTC**. `Date from` peut précéder de très loin l'ouverture du compte : la vraie première date est celle de la première opération.
- **Nombres** : vrais nombres, avec un point dans les textes de commentaire.
- **Identifiants** : `ID` est du texte ; `Position ID` est du texte dans `Cash Operations` et un nombre dans `Closed Positions`.
- **Devise** : écrite seulement dans le résumé de `Open Positions` (`Currency`) et dans le nom du fichier.
- **Cellules vides** : texte vide, y compris dans des colonnes de nombres.

## La source des opérations : `Cash Operations`

Colonnes : `Type`, `Instrument`, `Ticker`, `Category`, `Time`, `Amount`, `ID`, `Comment`, `Product`, `Position ID`. `Amount` est signé, en euros.

| `Type` | Ce que c'est | Dans Vigie |
|---|---|---|
| `Stock purchase` | achat, action ou fonds coté | `BUY` |
| `Stocks/ETF sale` | vente | `SELL` |
| `Dividend` | dividende brut ; pas de `Position ID` | `DIVIDEND` |
| `Withholding tax` | retenue à la source, ligne séparée, même titre et même heure que le dividende | retirée du dividende, notée comme son impôt. Sans dividende correspondant : ligne à part, signalée |
| `SEC fee` | frais sur vente américaine, **un ou plusieurs jours après** la vente | frais, ligne à part |
| `Tax IFTT` | taxe française sur les transactions, après l'achat | frais, ligne à part : la page Frais ne compte que les frais des ordres |
| `Free funds interest` | intérêts sur les espèces | `INTEREST` |
| `Deposit`, `Withdrawal` | versement, retrait | `DEPOSIT`, `WITHDRAWAL` |
| `PEA deposit` | argent qui **quitte** ce compte vers le PEA (montant négatif) | `WITHDRAWAL` |
| `PEA return full` | argent qui revient du PEA | `DEPOSIT` |
| `Close trade`, `Swap`, `Correction`, `Adjustment fee`, `Dividend equivalent` | CFD (`Category` = `CFD`) | laissés de côté |

Quantité et prix ne sont **que dans le commentaire** :

- `OPEN BUY 5.5 @ 100` ou `OPEN BUY AIR.FR 2 @ 150` : le symbole est présent ou non selon la date ;
- `CLOSE BUY 4/10 @ 422.2222` : 4 titres vendus sur les 10 d'alors. Sans barre, tout est vendu ;
- `MSFT.US USD 0.8300/ SHR` : dividende par action, devise d'origine ;
- `MSFT.US USD WHT 15%` : taux de la retenue.

Le prix est dans la devise de cotation, le montant en euros. Le prix en euros est donc `montant ÷ quantité`.

## Pièges

1. **Un même symbole peut être au comptant et en CFD.** On trie sur `Category`, jamais sur le symbole. Au comptant : `STOCK`, `ETF`, `ETC`, `ETN`.
2. **Le suffixe ne dit pas la devise.** `.UK` peut être coté en euros. Le taux de conversion de `Closed Positions` (1 pour l'euro) le dit, mais il est parfois vide.
3. **Les frais arrivent après leur vente**, avec le `Position ID` mais pas l'`ID` de la vente. Les fondre dans la vente changerait une opération déjà importée, que D5 refuserait : ils restent des lignes à part.
4. **`Product` vaut `My Trades` partout**, même pour les virements vers le PEA. Il ne dit pas si le compte est un CTO : la question de la maquette reste nécessaire.
5. **Aucun ISIN.** Seulement le symbole XTB et un nom court.
6. **Les frais de change ne sont pas écrits.** Ils sont compris dans le taux : Vigie ne peut pas les montrer et doit le dire.
7. `Closed Positions` recopie des chiffres de `Cash Operations`. Vigie ne la lit pas.
8. **Les positions ouvertes sont celles du jour de l'export**, même si la période demandée s'arrête avant : elles ne contrôlent les opérations que si la période va jusqu'à ce jour.

## Pas encore vu

Export d'un PEA, export dans une autre langue, division d'actions, transfert de titres, achat d'une fraction d'action, dividende d'un ETF ou d'une action française, compte en devise. Un cas non reconnu suit D3 : refus si c'est un achat ou une vente, sinon gardé et signalé.

Le chemin exact dans xStation n'a pas pu être contrôlé : l'aide publique de XTB confirme l'export Excel de l'historique depuis la version web, sans plus de détail lu. À confirmer par l'utilisateur avant le texte définitif du formulaire (lot 110).

## Échantillons

| Fichier | Attendu |
|---|---|
| `complet.xlsx` | lu : 3 achats, une vente partielle et une totale, dividende et retenue, frais, taxe, PEA, CFD sur un ETF détenu aussi au comptant |
| `debut.xlsx` | période plus courte du même compte, pour le réimport |
| `type-inconnu.xlsx` | lu, un type signalé |
| `montant-change.xlsx` | après `complet.xlsx` : une opération connue diffère, rien n'est importé |
| `ecart-positions.xlsx` | écart de quantité montré avant l'ajout |
| `ligne-illisible.xlsx`, `colonne-absente.xlsx`, `en-dollars.xlsx`, `total-faux.xlsx`, `etranger.xlsx` | refusés |
| `vide.xlsx` | aucune opération |
