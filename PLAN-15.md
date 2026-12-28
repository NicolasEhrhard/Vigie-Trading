# Étude, étape 15 : Linxea suivi par le relevé de situation (PDF)

Étude du 28 décembre 2026. L'export Excel de l'étape 14 ne donne qu'une photo : ni versements, ni opérations, ni frais. L'utilisateur a trouvé dans son espace Linxea le **Relevé de Situation** au format PDF, émis par Spirica, qui les donne. **Validé le 28 décembre 2026**, avec la maquette [maquettes/linxea-releve.html](maquettes/linxea-releve.html). Point de départ : `main`, après `e505537`, Vigie 0.14.5, SQLite v13. Les lots jusqu'à 145 sont pris : ceux-ci commencent au 146.

## Verdict

Faisable. Le relevé liste **toutes les opérations depuis l'origine** du contrat : on en tire le versé, le gain réel, l'historique, les frais, la courbe et la part imposable d'un rachat. Le point à prouver en premier est la lecture du PDF, que Vigie ne sait pas faire.

## 1. Ce que contient le relevé

Relevé sur un vrai fichier de quatre pages, lu hors du dépôt. Rien n'en est recopié ici.

| Partie | Contenu |
|---|---|
| En-tête | nom, adresse, produit, numéro de contrat, **date d'effet**, date d'arrêté |
| Situation | par support : nom, ISIN, valeur de part, date de valeur, parts, valeur, pourcentage ; total |
| Prix de revient | par support : PRM, plus-value en euros et en % |
| Valeur de rachat | un montant |
| Détail des opérations | par opération : libellé, date de valeur, montant brut ; par support : montant net, valeur de part, parts, date de valeur |

Libellés vus : « Versement initial », « Versement libre programmé », « Arbitrage de fin de délai de renonciation », « Arbitrage ponctuel », « Frais de gestion sur UC ».

**Contrôles faits sur ce fichier** : la somme des parts de chaque opération redonne les parts de la situation ; montant = parts × valeur de part à l'arrondi près ; chaque arbitrage se solde à zéro ; valeur = versements + variations des supports, au centime.

**Cours** : pour les quatre ETF du fichier, vendus compris, les cours de Yahoo retrouvent la valeur de part des opérations aux dates comparées (à un demi-pour-cent près). Un ETF coté en dollars demande la conversion, que Vigie fait déjà.

**Pas encore vu** : rachat, versement libre non programmé, frais sur versement (brut différent du net), revenus distribués, participation aux bénéfices du fonds en euros, frais de gestion pilotée, SCPI, support sans cours.

## 2. Ce que Vigie montrera

| Demande | Calcul |
|---|---|
| Versé, retiré | somme des versements bruts, somme des rachats |
| **Gain réel** | valeur + retiré − versé ; en % du versé |
| Historique | les opérations, la plus récente d'abord |
| Courbe | chaque jour depuis le premier versement : parts détenues × clôture, plus le fonds en euros ; à côté, le versé cumulé |
| Frais | somme des prélèvements, par année |
| 8 ans | date d'effet + 8 ans, sans saisie |
| Part imposable d'un rachat | montant racheté × (valeur − versements restants) / valeur, jamais négative |

Le gain par support reste celui du PRM (page Positions). Il diffère du gain réel : il ignore les frais pris en parts et les supports vendus. L'écran dit lequel est lequel.

Ni rendement annualisé (peu parlant sous un an), ni montant d'impôt : il dépend de la situation de la personne.

## 3. Décisions

- **D1** — Le relevé PDF **remplace** l'export Excel : un seul fichier à déposer, qui contient tout. Le lecteur Excel et ses échantillons sont retirés. Les relevés déjà importés restent, et le contrat est reconnu par son numéro.
- **D2** — Le PDF est lu sur l'ordinateur, par une bibliothèque Rust (première dépendance pour cela). Aucun texte du fichier ne part ailleurs.
- **D3** — Le fichier est refusé en entier si : un libellé d'opération est inconnu (il est nommé dans le message), les parts d'un support ne retombent pas sur la situation, un montant ne vaut pas parts × valeur de part, ou le total ne retombe pas. Rien ne se corrige à la main.
- **D4** — Chaque relevé donne tout depuis l'origine : il **remplace** les opérations du contrat. Un relevé qui en contient moins que celui déjà gardé est refusé.
- **D5** — Le relevé écrit aussi la situation comme un relevé daté, dans les tables de l'étape 14 : Positions continue de marcher. La date reste celle de la cotation la plus récente.
- **D6** — Entre deux relevés : règle de l'étape 14 (D6), parts × dernier cours. Le gain réel suit.
- **D7** — Courbe : un support sans cours à la date voulue garde la dernière valeur de part connue par une opération ou un relevé. Vigie n'estime aucun intérêt du fonds en euros.
- **D8** — Le PDF ne donne pas de catégorie : sans parts, fonds en euros ; nom commençant par « SCPI » ou « SCI », immobilier ; sinon ETF et fonds.
- **D9** — De l'en-tête, Vigie ne garde que le produit, le numéro (masqué à l'écran) et la date d'effet. Ni nom, ni adresse, ni copie du fichier.
- **D10** — Pages : Positions, Bilan, **Opérations**. Fiscalité et frais tiennent dans le Bilan.

Cela revient sur trois décisions de l'étape 14 : la courbe d'avant le premier relevé (D8), les versements (D9) et l'historique (D10).

## 4. Les lots

| Lot | Contenu | Vérifié quand | Arrêt et retour vers l'utilisateur |
|---|---|---|---|
| 146 | Essai de lecture du vrai PDF hors du dépôt, choix de la bibliothèque, `docs/linxea.md`, PDF d'exemple inventés | chaque tableau relu ligne par ligne, noms de supports sur deux lignes compris | le texte ne se lit pas de façon sûre |
| 147 | Tables des opérations (migration qui ne fait que créer), calculs du § 2 | tests sur chiffres inventés ; photographies des autres courtiers identiques | |
| 148 | Lecteur du relevé et contrôles de D3 et D4 | un test par échantillon, refus compris | |
| 149 | Dépôt, aperçu, ajout ; retrait de l'export Excel | relevé redonné, relevé plus ancien, base venant de 0.14.5 | |
| 150 | Bilan, gain réel en haut, page Opérations | recette avec le vrai contrat : mêmes chiffres qu'à la main | |
| 151 | Courbe jour par jour, cours des supports vendus compris | sans cours, dernière valeur connue, jamais 0 € | |
| 152 | Livraison : photographie, `connecteurs.md`, `NOUVEAUTES.md` | | |

Le numéro de migration est pris à la livraison. Un essai se fait sur une copie de la base (`VIGIE_DATA_DIR`).

## 5. Ce qu'il faut de l'utilisateur

1. Valider ce plan et la maquette.
2. Plus tard, un relevé après un rachat, des revenus ou la participation du fonds en euros : ces lignes n'ont jamais été vues.

Le relevé contient son nom, son adresse et son numéro de contrat : il ne doit jamais entrer dans le dépôt, qui est public.
