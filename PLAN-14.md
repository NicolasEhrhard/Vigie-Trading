# Étude, étape 14 : l'assurance vie Linxea Spirit 2 (Spirica, espace Sylvea)

Étude du 25 décembre 2026 pour le contrat de l'utilisateur, **Linxea Spirit 2**, assuré par Spirica. Réécrite le même jour : l'utilisateur a fourni un **export Excel** de son espace Linxea, que les recherches n'avaient pas trouvé. **Validé le 25 décembre 2026**, avec la maquette [maquettes/linxea.html](maquettes/linxea.html). Point de départ : `main`, après `270d5c0`, Vigie 0.14.4, SQLite v12. Les lots 125 à 137 sont pris par IBKR ([PLAN-13.md](PLAN-13.md)) : ceux-ci commencent au 138.

## Verdict

Faisable, et plus simple que XTB pour la lecture. L'espace Linxea exporte un fichier Excel d'une ligne par support, avec ISIN, parts, valeur, prix de revient et plus-value. L'utilisateur le dépose dans Vigie, comme celui de XTB.

Le fichier est une **photo du contrat**, pas une liste d'opérations. Vigie garde chaque export comme un relevé daté et actualise la valeur entre deux relevés.

## 1. Les accès possibles

| Accès | Constat | Verdict |
|---|---|---|
| **Export Excel de l'espace Linxea** | lu sur un vrai fichier (§ 2) | **retenu** |
| Se connecter à la place de l'utilisateur | code par e-mail ou SMS ; pannes d'agrégateur attribuées par Finary à un blocage de Linxea ; le même espace mène aux arbitrages et aux rachats | **écarté** : fragile, et pas en lecture seule par construction |
| API ouverte aux clients | aucune trouvée | rien à ce jour |
| Tableaux de Sylvea copiés, relevé de situation en PDF | inutiles pour les positions | abandonnés ; Sylvea reste la seule piste pour l'historique des opérations |

## 2. Ce que contient l'export

Relevé sur un vrai fichier, lu hors du dépôt. Il ne comptait qu'**un contrat et un support, un ETF** : le reste est à confirmer.

Une feuille, « Tous les comptes ». Les en-têtes sont en ligne 1, puis une ligne par support :

| Colonnes | Forme dans le fichier | Usage |
|---|---|---|
| Placement, N° Contrat, Produit | texte | reconnaître le contrat |
| Titulaire 1, Titulaire 2 | texte | **jamais gardées** |
| Catégorie, Sous-catégorie | texte | groupes de supports |
| Nom du support, ISIN | texte | support |
| Nbre de parts | **texte**, point décimal, 6 décimales | quantité |
| Dernière cotation, Date | nombre ; **texte** `jj/mm/aaaa` | valeur de part et son jour |
| Somme en Compte, Plus ou Moins Value, Prix de Revient Moyen | nombres, 2 décimales | valeur, contrôle, PRM |
| Perf.% (7 colonnes) | texte, virgule décimale, parfois vide | non lues |

Contrôles faits sur ce fichier :

- parts × cotation redonne la somme en compte, et parts × (cotation − PRM) redonne la plus-value, au centime ;
- la cotation est égale, au centime, à la clôture de Yahoo du même jour, trouvée par l'ISIN sur Xetra ;
- `calamine`, déjà dans Vigie, lit le fichier. `Value::number()` de `xtb/workbook.rs` refuse les nombres écrits en texte : les parts et la date demandent leur propre lecture.

**Absents du fichier** : total versé, total racheté, date d'ouverture, opérations, frais, date de l'export (elle n'est que dans le nom du fichier).

**Encore inconnu** : la ligne d'un fonds en euros ou d'une SCPI (ISIN, parts, PRM vides ?), la gestion pilotée, et un export à plusieurs contrats, dont certains chez un autre assureur.

## 3. Ce que disent les conditions du contrat

[Conditions générales CG4445 du 1er septembre 2026](https://www.linxea.com/assets/uploads/2020/08/SPK_LINXEA_CG4445_20260901_VDEF-1.pdf). L'étude partait de celles du 1er juillet 2025 ; les frais, leur prise en parts et l'arrondi à 5 décimales y sont toujours (relu au lot 138).

| Règle | Conséquence pour Vigie |
|---|---|
| Frais de 0,125 % par trimestre, pris **en diminuant le nombre de parts** (art. 12.2) | la quantité baisse sans vente : ce n'est pas un écart ni un gain réalisé |
| Gestion pilotée : 0,05 à 0,175 % de plus par trimestre | même traitement |
| Revenus réinvestis à 100 % **en parts** du même support ; dividendes des ETF et actions versés sur le fonds en euros | la quantité monte sans versement |
| Parts arrondies à 5 décimales, écrites avec 6 dans l'export | sans effet : aucune quantité n'est recalculée |
| Fonds en euros : la participation aux bénéfices de l'année est ajoutée en date du 31 décembre, une fois le taux connu | en cours d'année, la valeur affichée est prudente ; le relevé de février ou mars la fait monter d'un coup |
| « Croissance Allocation Long Terme » : parts propres à l'assureur | pas de cours public à attendre |

Ces règles confirment qu'il ne faut pas traiter Linxea comme XTB, qui rejoue des achats et des ventes. **Le relevé est la référence.**

> gain d'un support = parts × (cours − PRM)
> gain affiché = somme des supports qui ont un PRM

Ce n'est pas le gain du contrat depuis l'ouverture : les supports déjà vendus et le fonds en euros n'y sont pas. L'écran dit « sur mes supports », jamais « depuis le début ».

## 4. Les cours entre deux relevés

Essai du 25 décembre 2026 : recherche sur Yahoo des 43 ISIN de l'[avenant ETF de Spirica](https://www.linxea.com/assets/uploads/2024/04/Avenant-ETF-Spirica-1-2.pdf), une liste ancienne et plus courte que l'offre actuelle.

| Résultat | ETF |
|---|---|
| trouvés sur une place habituellement en euros | 34 |
| trouvé ailleurs seulement (Londres) | 1 |
| non trouvés | 8 |

La cause des 8 absences n'est pas établie (fonds fusionnés, par exemple). L'essai porte sur la recherche, pas sur la justesse des cours.

- **Fonds non cotés** : sur les deux essayés, un trouvé par ISIN ; l'autre, Carmignac Investissement, seulement par son code Yahoo.
- **SCPI, SCI, fonds en euros** : la valeur du relevé reste affichée.

Pour les ETF, Spirica retient le cours de clôture : la valeur de part du relevé doit donc retrouver la clôture de Yahoo du même jour. C'est le contrôle de D6 ; il réussit sur le support de l'utilisateur.

## 5. Ce que Vigie a déjà

| Déjà là | Pour Linxea |
|---|---|
| Un onglet par courtier, pages séparées par connexion | repris |
| Aperçu, ajout en une transaction, retrait, bandeau de fraîcheur | parcours repris ; `views/imports.rs` et `xtb/import.rs` nomment `XTB_CONNECTION`, à généraliser (**même travail que le lot 127 d'IBKR**, à faire une seule fois) |
| Page Positions partagée entre Trade Republic et IG | reprise, alimentée par les relevés |
| Cours et clôtures de Yahoo (`sync/quotes.rs`) | repris ; il part des codes de XTB, il faudra partir de l'ISIN |
| Contrôle de la clé d'un ISIN (`xtb/matching.rs`) | repris ; aucune association à la main, le fichier donne l'ISIN |
| `AccountKind` : PEA, CTO, Crypto ; `Family` : au comptant, à levier | aucun ne convient ; les contraintes de la table `accounts` les refusent aussi |

Aucune dépendance nouvelle.

## 6. Décisions

- **D1** — Une famille `INSURANCE` et ses **propres tables**, comme pour IG : contrats, relevés, lignes de relevé. Aucune table existante n'est reconstruite ; les chiffres des autres courtiers ne peuvent pas bouger.
- **D2** — Le courtier est `LINXEA`, l'assureur est une propriété du contrat. L'export couvre tous les contrats Linxea ; seul Spirit 2 a été vu.
- **D3** — L'utilisateur dépose l'export Excel. Les colonnes sont cherchées par nom, jamais par position. Une colonne utile absente ou une ligne illisible fait refuser le fichier entier.
- **D4** — Contrôle de chaque ligne : parts × cotation doit redonner la somme en compte, à l'arrondi près. Rien ne se corrige à la main.
- **D5** — Le relevé porte la date de cotation la plus récente du fichier. Un relevé n'en efface pas un autre ; redonner celui du même jour demande confirmation. Un même support sur deux lignes reste sur deux lignes.
- **D6** — Entre deux relevés : parts × dernier cours. Un cours Yahoo n'est retenu que s'il retrouve la valeur de part du relevé à la même date. Fonds en euros et supports sans cours gardent la valeur du relevé ; aucun intérêt n'est estimé.
- **D7** — Une quantité qui change entre deux relevés est montrée comme telle. Vigie ne devine pas si ce sont des frais, des revenus ou un arbitrage.
- **D8** — La courbe du contrat relie les relevés. Vigie n'invente pas les valeurs d'avant le premier.
- **D9** — Pages : Positions, puis Bilan (valeur, gain sur les supports, répartition). Ni versements ni rachats : le fichier ne les donne pas, et Vigie ne les demande pas. Ni Screener, ni Suivis, ni courbe du jour.
- **D10** — Pas d'historique des opérations : l'export n'en a pas.
- **D11** — Fiscalité à part : la date d'ouverture, facultative et demandée une fois, donne le passage des 8 ans. Pas de simulation de rachat : elle demanderait le total versé.
- **D12** — Vigie ne demande **jamais** l'identifiant ni le mot de passe. Du fichier, elle ne garde que les colonnes utiles : ni nom, ni copie du fichier. Le numéro de contrat ne sert qu'à reconnaître le contrat, et reste masqué à l'écran.

## 7. Les lots

| Lot | Contenu | Vérifié quand | Arrêt et retour vers l'utilisateur |
|---|---|---|---|
| 138 | Écrire `docs/linxea.md` à partir du vrai export, puis des échantillons inventés | format décrit, sans aucune donnée personnelle | |
| 139 | Maquette de l'ajout et de l'onglet. *Dessinée le 25 décembre 2026, reprise après l'export* | validée par l'utilisateur | |
| 140 | Tables, famille `INSURANCE`, connecteur, calcul des gains | migration sans perte ; photographies des autres courtiers identiques | |
| 141 | Lecteur de l'export, contrôle de D4 | un test par échantillon, refus compris : colonne absente, montant faux, export de XTB | |
| 142 | Ajout dans Vigie : aperçu, retrait, bandeau de fraîcheur | relevé redonné, relevé plus ancien, retrait sans toucher aux autres | |
| 143 | Cours par ISIN, contrôle de D6 | sans cours, valeur du relevé, jamais 0 € | |
| 144 | Onglet : Positions puis Bilan, date des 8 ans | recette avec le vrai contrat | |
| 145 | Livraison : photographie, `connecteurs.md`, `NOUVEAUTES.md` | | |

Un fonds en euros ou une SCPI n'a jamais été vu dans un vrai export : ces lignes sont lues si leur montant est clair, sinon le fichier est refusé. À reprendre quand l'utilisateur en aura un.

Le numéro de migration est pris à la livraison. Les § 0 de PLAN-11 s'appliquent. Un essai se fait sur une copie de la base (`VIGIE_DATA_DIR`), car un nouveau format empêche la Vigie installée de s'ouvrir.

## 8. Ce qu'il faut de l'utilisateur

1. ~~Valider ce plan et la maquette.~~ Fait le 25 décembre 2026.
2. Plus tard, un second export : il montrera ce qui change après un versement ou un prélèvement de frais.
3. Un export avec un fonds en euros ou une SCPI, s'il en prend un.

L'export contient son nom et son numéro de contrat : il ne doit jamais entrer dans le dépôt, qui est public.
