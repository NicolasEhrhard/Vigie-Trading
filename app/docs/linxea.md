# Linxea : ce que contient le Relevé de Situation (lot 146)

Document de l'étape 15 (PLAN-15). Relevé sur **un vrai relevé de l'utilisateur**, lu hors du dépôt. Rien de ce fichier n'est recopié ici. Les exemples et les fichiers de `linxea-samples/` sont **inventés** (`node scripts/linxea-echantillons.mjs` les refabrique).

Il remplace l'export Excel de l'étape 14, qui n'était qu'une photo du contrat.

## Le fichier

Un PDF émis par Spirica, téléchargé depuis l'espace Linxea. Texte en chaînes simples (polices standard, WinAnsi), chacune placée par elle-même : `linxea/pdf.rs` les range en lignes. Un PDF écrit autrement est refusé.

| Partie | Repère | Ce que Vigie lit |
|---|---|---|
| En-tête | « Votre contrat », « Votre numéro de contrat », « Date d'effet » | produit, numéro (masqué à l'écran), date d'ouverture. **Ni nom ni adresse** |
| Situation | « SITUATION AU … » | par support : nom, ISIN, valeur de part, date, parts, valeur ; la valeur atteinte |
| Prix de revient | « PRIX DE REVIENT MOYEN AU … » | le PRM par support |
| Opérations | « DÉTAIL DES OPÉRATIONS » | tout depuis l'origine : libellé, date, montant brut ; par support : montant net, valeur de part, parts, date |

## Règles de lecture

1. Les chiffres se reconnaissent à **leur écriture** (euros, date, parts, pourcentage), pas à leur colonne.
2. Un nom long est écrit sur deux lignes, autour de celle des chiffres : elles sont rassemblées.
3. Libellés connus : « Versement… », « Arbitrage… », « Frais de gestion… ». **Tout autre fait refuser le fichier entier**, en le nommant.
4. Contrôles : parts × valeur de part = montant, à l'arrondi du centime ; un arbitrage se solde à zéro ; un versement ne place pas plus que son montant brut ; les parts des opérations redonnent celles de la situation ; les supports redonnent la valeur atteinte.
5. Le relevé est daté de la cotation la plus récente, et non du jour où il a été demandé.
6. Sans parts, un support est un fonds en euros ; un nom qui commence par « SCPI » ou « SCI » est de l'immobilier.

## Pas encore vu

Rachat, frais sur versement, revenus distribués, participation aux bénéfices du fonds en euros, gestion pilotée, SCPI, support sans cours. Le premier rachat ou revenu fera refuser le relevé : à reprendre avec ce fichier-là. Dans les échantillons, la ligne d'un fonds en euros **détenu** est une supposition.

## Échantillons

| Fichier | Attendu |
|---|---|
| `releve.pdf` | lu : huit opérations, un ETF, un détail sur deux pages |
| `avant.pdf` | un relevé plus ancien du même contrat |
| `autre-contrat.pdf` | lu : un autre contrat, en fonds en euros |
| `rachat.pdf`, `parts-fausses.pdf`, `montant-faux.pdf`, `arbitrage-faux.pdf`, `total-faux.pdf`, `sans-operation.pdf`, `etranger.pdf` | refusés |

Le vrai fichier contient nom, adresse et numéro de contrat : il ne doit jamais entrer dans le dépôt. Pour le relire : `VIGIE_LINXEA_REEL=<fichier> cargo test --lib a_real_statement -- --ignored --nocapture`, qui ne dit que des totaux.
