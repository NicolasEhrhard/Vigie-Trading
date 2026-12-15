# Plan de construction, étape 6 : Vigie 0.10.0

Plan du 15 décembre 2026. Point de départ vérifié dans le dépôt : branche `codex/etape-5`, `9276d16` (lot 70), Vigie 0.9.0, SQLite v7. Ce plan prolonge [PLAN.md](PLAN.md) à [PLAN-5.md](PLAN-5.md). Le dernier lot numéroté est le 70. Cible proposée : 0.10.0. Vérifier les versions au moment de construire.

Point de départ produit : étude de Finary du 15 décembre 2026. Ses pages publiques ont été lues : accueil, tarifs, suivi de patrimoine, budget, détecteur de frais, dividendes, diversification et crypto. Vigie mesure déjà mieux la performance d’un portefeuille boursier : rendement avec les dates des flux, référence passive, Miroir. Il lui manque surtout trois choses que Finary vend dans ses offres payantes. Ce plan ne reprend que celles-ci. Vigie doit aider à répondre à trois questions. Combien mes frais me coûteront-ils avec le temps ? Où me mène mon rythme actuel ? Ma répartition réelle s’éloigne-t-elle de celle que je me suis fixée ?

| Ordre | Chantier | Première livraison utilisable | Limite principale | Lots |
|---|---|---|---|---|
| 1 | Coût des frais dans le temps | Coût cumulé des frais courants des ETF sur 10, 20 et 30 ans, et équivalents connus du même indice | Frais courants inconnus pour certains fonds ; catalogue d’équivalents à tenir à jour | 72 à 74 |
| 2 | Objectifs et projection | Objectifs datés, trois hypothèses, versement nécessaire, trajectoire réelle comparée à la trajectoire prévue | Hypothèses personnelles, aucune prévision | 75 et 76 |
| 5 | Répartition cible | Écart entre la répartition réelle, ETF ventilés, et une cible saisie | Compositions incomplètes | 77 et 78 |
| — | Livraison | 0.10.0 | — | 71, 79, 80 |

Les trois chantiers fonctionnent hors ligne, sans clé et sans Claude. Ils réutilisent des calculs existants : `domain/costs.rs`, `domain/perf.rs`, `domain/lookthrough.rs`, la référence passive et le simulateur du lot 70.

**Révision du 15 décembre 2026, après essai** — Le chantier 2 « Objectifs » est remplacé par une **Projection** : versements mensuels, retraits annuels, rendement moyen repris du passé, année à partir de laquelle les gains couvrent les retraits ou année d’épuisement du capital (maquette validée : `maquettes/projection.html`). Les tables `goals` et `goal_revisions` sont retirées de la migration v8 avant toute publication ; les hypothèses sont gardées localement. Le reste du § 5.2 et les lots 75 et 76 sont remplacés par ce chantier. Le lot 79 reste reporté.

---

## 0. Règles pour l’exécutant

1. Reprendre les § 0 de PLAN-5 sans exception : branche proposée `codex/etape-6` à partir de l’état livré de l’étape 5, un commit local par lot « Lot N : titre », suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`, dépôt public sans donnée personnelle, aucun envoi, tag ni publication.
2. **Aucune recommandation, aucun ordre, aucun dimensionnement conseillé.** Cette règle tranche les trois chantiers :
   - les équivalents d’ETF sont des faits comparés sur plusieurs critères, jamais « le meilleur choix » ni « à remplacer » ;
   - un versement nécessaire est le résultat arithmétique d’une hypothèse saisie, présenté comme tel ;
   - un écart à la cible est donné en points et en euros, jamais comme un montant « à acheter » ou « à vendre ».
3. Les calculs sont faits en Rust, dans `domain/`, sans accès réseau. L’écran ne recalcule rien qui soit enregistré.
4. Textes par `textContent` ou création de nœuds. Réutiliser `format.ts`, `discret.ts`, `montant`, `montantSigne`, `pctPerso`. En mode discret, masquer aussi les montants cibles, les versements, les hypothèses, les axes des courbes projetées et les résumés accessibles.
5. Mentions obligatoires, courtes, à reprendre telles quelles là où le chiffre apparaît : « Projection sur tes hypothèses, pas une prévision. » et « Hors impôts et frais d’ordres, sauf mention. »

## 1. Décisions de conception

- **Hypothèses visibles et datées.** Toute projection affiche son taux, son horizon, sa date de calcul et la valeur de départ utilisée. Vigie ne choisit aucun rendement par défaut autre que 0 %. Deux boutons permettent de reprendre un rendement passé, avec sa période. Le premier reprend le rendement annuel du périmètre, celui du Bilan. Le second reprend le rendement annualisé de la référence passive sur 5, 10 ou 20 ans, quand les cours existent.
- **Même valorisation que le Bilan.** Les valeurs de départ, les poids et les périmètres sont ceux du Bilan : PEA, CTO, crypto, un compte ou l’ensemble. Aucun second calcul de valeur.
- **Trois états.** Disponible, partiel avec couverture (« frais connus pour 4 ETF sur 5 », « 82 % de la valeur ventilée »), indisponible avec motif. Un frais inconnu n’est jamais compté comme 0 %.
- **Euros courants par défaut.** Une option affiche la projection en euros d’aujourd’hui, avec une inflation saisie, 0 % au départ.
- **Données personnelles.** Objectifs, cibles et hypothèses sont locaux. Ils restent hors des exports par défaut, des notifications Windows et des prompts. Claude ne les reçoit que si l’utilisateur clique sur une action dédiée, qui affiche la liste des champs transmis (lot 79).
- **D1 — Concentration et devises.** La 0.7.3 a retiré du Bilan le nombre effectif de lignes, le poids des 5 premières lignes et l’exposition par devise (`NOUVEAUTES.md`, PLAN-5 § 6). Ce plan **ne les réintroduit pas**. Le chantier 5 se limite à la comparaison avec une cible que l’utilisateur a lui-même fixée, sur les axes déjà affichés. Le « score de diversification » de Finary n’est pas repris. Décision de l’utilisateur du 15 décembre 2026 : laisser de côté.

## 2. Fichiers et interfaces

Chemins relatifs à `app/`. « Nouveau » signale un fichier à créer. Adapter au dépôt au début du lot.

| Zone | Points d’entrée et travail |
|---|---|
| Calcul | Étendre `domain/costs.rs` (projection). Nouveaux `domain/projection.rs` (intérêts composés, versements, inflation, versement nécessaire, date d’atteinte), `domain/goals.rs`, `domain/allocation.rs`. Réutiliser `domain/perf.rs` pour la trajectoire réelle et `domain/lookthrough.rs` pour la ventilation. |
| Données | Nouveau `src-tauri/data/etf-equivalents.json` : catalogue public d’équivalents (§ 4). Nouveau `db/migrate_v8.sql`. Requêtes dans `db/repo.rs` ou un nouveau `db/goals.rs`. |
| Commandes | Nouvelles vues `views/frais.rs`, `views/objectifs.rs`, `views/repartition.rs`, déclarées dans `views/mod.rs` et le registre Tauri de `lib.rs`. Contrats dans `src/api.ts`. |
| Écran | Nouveaux `src/ui/fraisView.ts`, `objectifsView.ts`, `repartitionView.ts`. Brancher dans `bilanView.ts`, `rapport.ts` (section des frais existante), `dashboardWidgets.ts` (tuiles), `palette.ts`, `views.ts`, `src/main.ts`. Nouveau `styles/etape6.css`. |
| Simulateur | `src/ui/simulationPanel.ts` et `simulationResult.ts` : afficher l’écart à la cible après l’opération simulée (§ 5.3), sans rien changer au calcul du lot 70. |
| IA | `ai/tools.rs`, `ai/prompts.rs` : outil facultatif du lot 79 seulement. |
| Documentation | Nouveaux `docs/calculs-etape6.md` (formules et exemples du § 5), `docs/sources-etape6.md` (catalogue, dates, droits). README et `NOUVEAUTES.md` à la livraison. |

Commandes proposées :

| Lecture ou calcul | Écriture explicite |
|---|---|
| `fees_projection(scope, horizons, ratePct, monthly?)` | — |
| `fund_equivalents(isin)` | `fund_equivalent_save(row)`, `fund_equivalent_delete(id)` (ajouts personnels) |
| `goals_list()`, `goal_get(id)`, `goal_preview(input)` | `goal_save(input, baseRevision)`, `goal_archive(id)`, `goal_delete(id)` avec confirmation |
| `allocation_get(scope, axis)` | `allocation_target_save(axis, rows, baseRevision)` |

Contrats en camelCase. Chaque lecture renvoie la date de calcul, la couverture, les avertissements et les motifs d’absence avec les chiffres. Les écritures refusent une révision concurrente. L’écran ignore une réponse tardive après changement de périmètre ou de saisie. Un aperçu (`goal_preview`) n’écrit jamais rien.

## 3. Base de données : version 8

État vérifié : `SCHEMA_VERSION = 7` dans `db/mod.rs`. Ajouter `migrate_v8.sql` à la suite, dans la transaction existante, y compris pour une installation neuve. Taux en points de base entiers, montants en euros selon les conventions du Bilan, dates civiles ISO, instants UTC entiers.

| Table | Clé et contenu minimal |
|---|---|
| `goals` | PK entière, nom (1 à 80 caractères), périmètre (`ALL`, `PEA`, `CTO`, `CRYPTO` ou identifiant de compte), montant cible > 0, date cible, état `ACTIVE`/`ARCHIVED`, création, révision courante. Au plus 20 objectifs actifs, contrôlé en Rust. |
| `goal_revisions` | FK objectif avec suppression en cascade, révision, instant, versement mensuel ≥ 0, trois taux (prudent ≤ central ≤ favorable, de −20 % à +30 %), inflation (0 à 20 %), origine de chaque taux (`MANUAL`, `PORTFOLIO_IRR`, `PASSIVE_REF` avec sa période), valeur et date de départ figées. PK objectif et révision. Une révision enregistrée est immuable. |
| `allocation_targets` | PK axe, révision, libellé. Poids en points de base. Axes : `KIND` (type), `SECTOR` et `COUNTRY` (ventilés), `ACCOUNT`. La somme de chaque révision vaut 10 000, contrôlée dans la transaction. Libellé `OTHER` permis. |
| `fund_equivalents_user` | PK entière, ISIN de référence, ISIN équivalent, nom, frais courants, date de la source, note. Les ajouts personnels ne sont jamais écrits dans le catalogue livré. |

La trajectoire prévue d’un objectif se recalcule à partir de la révision et de sa valeur de départ figée. Elle n’est pas stockée point par point. Tester v0 à v7 vers v8, la réouverture, le rollback sur contrainte (somme ≠ 10 000, taux non ordonnés) et le refus d’une base v9. Une migration en échec ne fait pas avancer `user_version`.

## 4. Sources de données

- **Frais courants** : ceux que Trade Republic donne déjà (`Fund.ter` dans `domain/costs.rs`). Aucun nouvel appel.
- **Catalogue d’équivalents** (`data/etf-equivalents.json`) : une entrée par fonds, avec ISIN, nom, indice suivi, frais courants, date et lien du DIC de l’émetteur, réplication (physique complète, échantillonnée, synthétique), distribution ou capitalisation, devise, éligibilité au PEA, domicile. Partir des indices que `lookthrough::reference_fund` sait déjà reconnaître (MSCI World, MSCI AC World, S&P 500, Stoxx Europe 600, etc.). Le lot 71 fixe la liste. Uniquement des faits publiés par les émetteurs, vérifiés un par un. Noter dans `sources-etape6.md` la date de vérification de chaque ligne. Une ligne de plus de 12 mois s’affiche avec sa date et la mention « à vérifier ».
- **Rendements passés** : TRI du Bilan et cours de la référence passive déjà en cache. Une période incomplète est refusée, pas raccourcie en silence.
- **Compositions** : celles de `lookthrough.rs` et `db/funds.rs`, avec leur couverture.

## 5. Écran, comportement et calculs

### 5.1 Coût des frais dans le temps — chantier 1

**Où** : une section « Ce que tes frais coûteront » sous le tableau des frais du rapport (`rapport.ts`), et une tuile facultative « Frais sur 30 ans ».

**Calcul**, ligne par ligne pour chaque ETF de frais courants connus `t`, de valeur actuelle `V`, sur un horizon `H` en années et un rendement brut supposé `r` :

```
sans frais  = V × (1 + r)^H
avec frais  = V × ((1 + r) × (1 − t))^H
coût        = sans frais − avec frais
```

Avec un versement mensuel `C` réparti au prorata des valeurs, appliquer la même formule mois par mois, avec le taux mensuel équivalent. Les frais d’ordres des 12 derniers mois peuvent s’ajouter sur une ligne séparée, comme retrait annuel constant, si l’utilisateur coche l’option. Ils ne sont jamais mélangés aux frais courants.

**Exemple à reproduire en test** : `V = 10 000 €`, `r = 5 %`, `H = 30 ans`.

| Frais courants | Sans frais | Avec frais | Coût |
|---|---|---|---|
| 0,20 % | 43 219,42 € | 40 700,08 € | 2 519,35 € |
| 0,12 % | 43 219,42 € | 41 690,30 € | 1 529,13 € |
| 0,07 % | 43 219,42 € | 42 320,97 € | 898,46 € |

**Affichage** : horizons 10, 20 et 30 ans. Total, détail par ETF trié par coût, couverture (« frais connus pour 4 ETF sur 5, 91 % de la valeur des ETF »). Le taux `r` est modifiable, avec les deux boutons du § 1.

**Équivalents connus** : un tiroir par ETF liste les fonds du catalogue qui suivent le même indice, plus les ajouts personnels. Colonnes : frais courants, écart de coût sur l’horizon choisi (même formule), réplication, distribution, devise, PEA, date de la donnée. Tri par défaut sur le nom, pas sur les frais. Note fixe sous le tableau : « Même indice ne veut pas dire même résultat : réplication, écart de suivi, fiscalité et éligibilité au compte comptent aussi. Changer de fonds a un coût : frais d’ordres, écart de prix et, sur un compte-titres, impôt sur la plus-value. » Afficher à côté l’impôt estimé d’une vente de la ligne, avec le calcul existant de la fiscalité, et l’écart entre les deux prix déjà donné par `costs.rs`. Aucun mot du type « meilleur », « recommandé », « à remplacer ».

**Cas limites** : un ETF sans frais connus apparaît avec « frais inconnus » et sort du total. Pour une action ou une crypto, aucune ligne. Pour `r` négatif, le calcul reste valable et le coût diminue. Pour `H` = 0, le coût est nul. Un portefeuille sans ETF affiche un motif, jamais 0 €.

### 5.2 Objectifs et projection — chantier 2

**Où** : une vue « Objectifs », accessible depuis le Bilan et la palette, et une tuile « Objectif » qui montre un objectif choisi.

**Saisie** : nom, périmètre, montant cible, date cible, versement mensuel, trois taux, inflation. Un aperçu se met à jour pendant la frappe, sans écrire. « Enregistrer » crée une révision et fige la valeur et la date de départ.

**Calcul**, avec `m = (1 + r)^(1/12) − 1` et `N` mois restants :

```
V(k+1)               = V(k) × (1 + m) + C
valeur projetée      = V0 × (1+m)^N + C × ((1+m)^N − 1) / m       (C × N si m = 0)
versement nécessaire = (cible − V0 × (1+m)^N) × m / ((1+m)^N − 1)  (0 si déjà atteint)
date d'atteinte      = premier mois où V(k) ≥ cible, au plus 60 ans ; sinon « non atteint »
euros d'aujourd'hui  = valeur ÷ (1 + inflation)^(N/12)
```

**Exemple à reproduire en test** : `V0 = 20 000 €`, `C = 300 €/mois`, 10 ans.

| Hypothèse | Taux | Valeur projetée | En euros d’aujourd’hui (2 %) |
|---|---|---|---|
| Prudente | 2 % | 64 158,93 € | — |
| Centrale | 5 % | 78 886,84 € | 64 714,69 € |
| Favorable | 8 % | 97 215,78 € | — |

Pour une cible de 100 000 € à 5 %, le versement nécessaire vaut 436,78 € par mois. Afficher ce nombre sous la forme « avec 5 % par an, il faudrait 436,78 € par mois », jamais « verse 436,78 € ».

**Affichage** :
- un éventail de trois courbes, de la date de départ à la date cible ;
- la courbe réelle du périmètre, depuis la date de départ, calculée par `perf::value_at` ;
- un repère horizontal pour la cible ;
- en dessous : l’écart d’aujourd’hui entre le réel et la trajectoire centrale prévue, en euros et en points. Les versements réels sont séparés de la performance avec le même découpage que le Bilan : « tu as versé 2 100 € de moins que prévu ; à versements égaux, le portefeuille est 3,1 % au-dessus de la trajectoire centrale ».

L’historique des révisions reste consultable : une révision ne réécrit jamais la trajectoire prévue d’une révision antérieure.

**Liberté financière, option** : dépenses annuelles et taux de retrait saisis, sans valeur par défaut. Cible = dépenses ÷ taux de retrait. L’objectif est ensuite traité comme les autres. Le résultat se présente comme un calcul (« 30 000 € ÷ 3,5 % = 857 143 € »), sans commentaire sur la pertinence du taux.

**Cas limites** : date cible passée (refus à la saisie, objectif archivé proposé) ; périmètre vide ou compte supprimé (motif) ; cible déjà atteinte (versement nécessaire 0, date d’atteinte « atteint le … ») ; taux de −100 % ou moins (refus) ; changement de périmètre (nouvelle révision obligatoire).

### 5.3 Répartition cible — chantier 5

**Où** : un onglet « Ma cible » à côté du camembert du Bilan, sur les mêmes axes (`dashboardWidgets.ts`, `AXES`).

**Réel** : pour `KIND` et `ACCOUNT`, les valeurs directes du Bilan. Pour `SECTOR` et `COUNTRY`, la répartition ventilée de `lookthrough.rs`, avec sa couverture. La part non ventilée forme sa propre ligne « non ventilé ». Elle n’est jamais répartie au prorata.

**Cible** : saisie en pourcentages, somme de 100 % exigée avant d’enregistrer, ligne « Autre » permise. Une cible par axe, versionnée.

**Écart** : par libellé, `réel % − cible %` en points, et `écart × valeur du périmètre` en euros. Exemple de test : un périmètre de 50 000 € avec 30 000 € en ETF, 12 000 € en actions et 8 000 € en crypto, face à une cible 70 / 20 / 10. Écarts attendus : ETF −10 points (−5 000 €), actions +4 points (+2 000 €), crypto +6 points (+3 000 €). Libellés à employer : « au-dessus de ta cible » et « en dessous de ta cible », jamais « à vendre » ou « à acheter ».

**Lien avec le simulateur** : quand une cible existe sur l’axe affiché, le résultat d’une opération simulée (lot 70) ajoute une ligne « Écart à ta cible : avant → après » pour le libellé concerné. Aucun montant n’est proposé par Vigie. Les liquidités saisies dans le simulateur ne changent que le dénominateur, comme au lot 70.

**Cas limites** : un libellé de la cible absent du réel (réel 0 %) ; un libellé du réel absent de la cible (compté dans « Autre » s’il existe, sinon cible 0 %) ; une couverture de ventilation sous 70 % (avertissement visible au-dessus du tableau) ; un portefeuille vide (motif).

## 6. Ce qui ne change pas

- Aucun ordre, virement, plan d’épargne, conseil personnalisé ou accès supplémentaire à Trade Republic.
- Pas de changement du prix de valorisation, du TRI, du rapport existant, de la fiscalité, du simulateur du lot 70, des alertes ni des tuiles en place. Pas de nouvelle tuile ajoutée d’office au tableau de bord.
- Pas de réintroduction des mesures retirées en 0.7.3 (D1).
- Pas d’agrégation bancaire, de comptes hors Trade Republic, de budget, de communauté, de télémétrie ni de serveur. Ces fonctions de Finary restent hors de cette étape.

## 7. Vérifications dans `app/`

Reprendre le § 7 de PLAN-5 : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npx tsc --noEmit`, `npm run build`, et `npm run tauri build` pour la livraison. Les tests de calcul TypeScript existants (`scripts/simulation.test.mjs`) doivent toujours passer.

### 7.1 Jeux de recette

| Cas | Attendu observable |
|---|---|
| Exemples chiffrés des § 5.1, 5.2 et 5.3 | Résultats au centime près avant arrondi d’affichage |
| Ancienne base v7 fictive et installation vierge | Migration v8 correcte, rien de perdu, seconde ouverture identique |
| ETF sans frais connus, portefeuille sans ETF, portefeuille vide | Couverture ou motif, jamais 0 € inventé |
| Sans Internet, sans Claude | Les trois chantiers restent entièrement utilisables |
| Mode discret avant et après ouverture | Aucun montant, hypothèse, axe ou résumé accessible révélé |
| PEA, CTO, crypto, ensemble | Valeurs et dénominateurs identiques au Bilan |
| Deux fenêtres modifiant le même objectif ou la même cible | Seconde écriture refusée avec message, rien de perdu |
| Requête IA simulée | Aucun objectif, cible ni hypothèse transmis sans l’action dédiée |
| Relecture des textes | Aucun des mots interdits du § 0.2 ; recherche automatique dans les chaînes de l’interface |
| Petit écran, thème clair/sombre, zoom 150 %, clavier | Courbes et tableaux lisibles, focus visible, Échap ferme les tiroirs |

### 7.2 Mesures

Sur le jeu fictif de PLAN-5 § 7.2 : projection des frais sous 100 ms, aperçu d’objectif sous 50 ms pendant la frappe, répartition cible sous 250 ms. Noter médiane et 95e centile dans `docs/mesures.md`.

---

## 8. Lots

### Lot 71 : État initial et catalogue

Relever versions, tests et temps de départ. Établir la liste des indices couverts et remplir `etf-equivalents.json` à partir des DIC des émetteurs, avec date et lien. Écrire `sources-etape6.md`.

**Terminé quand** chaque ETF du jeu fictif a soit des équivalents datés, soit le motif de leur absence.

### Lot 72 : Migration v8 et projection des frais

Créer `migrate_v8.sql` avec les quatre tables du § 3 et ses tests de migration (v0 à v7 vers v8, rollback, refus de v9). Puis `domain/costs.rs` et `domain/projection.rs` : formules du § 5.1, versements, frais d’ordres séparés, couverture.

**Terminé quand** les migrations passent, le tableau du § 5.1 passe en test, ainsi que `r` négatif, `H` = 0 et un ETF sans frais.

### Lot 73 : Équivalents d’ETF

Chargement du catalogue, ajouts personnels dans `fund_equivalents_user`, commande `fund_equivalents`, impôt estimé et écart de prix d’une vente repris des calculs existants.

**Terminé quand** un ETF du MSCI World fictif liste ses équivalents avec tous les critères, qu’une ligne de plus de 12 mois porte « à vérifier » et qu’aucun tri ni libellé ne désigne un fonds préféré.

### Lot 74 : Écran des frais

Section du rapport, tiroir des équivalents, tuile facultative, mode discret.

**Terminé quand** les chiffres de l’écran sont identiques à ceux du test Rust et que la recette du § 7.1 passe pour ce chantier.

### Lot 75 : Moteur des objectifs

`domain/goals.rs`, révisions immuables, versement nécessaire, date d’atteinte, euros d’aujourd’hui, reprise des rendements passés avec leur période.

**Terminé quand** le tableau et le versement du § 5.2 passent en test et qu’une seconde révision laisse intacte la trajectoire de la première.

### Lot 76 : Vue Objectifs et tuile

Saisie avec aperçu, éventail, courbe réelle, séparation versements et performance, historique des révisions, option liberté financière, tuile.

**Terminé quand** un objectif fictif créé il y a deux ans montre la trajectoire prévue et la trajectoire réelle, et qu’aucune écriture n’a lieu pendant la frappe.

### Lot 77 : Moteur de répartition cible

`domain/allocation.rs` : réel par axe, ventilé et non ventilé, écarts en points et en euros, cible versionnée.

**Terminé quand** l’exemple 50 000 € du § 5.3 passe et que la part non ventilée reste sur sa propre ligne.

### Lot 78 : Écran de la cible et lien avec le simulateur

Onglet « Ma cible », saisie, tableau des écarts, avertissement de couverture, ligne « avant → après » dans le résultat du simulateur.

**Terminé quand** une opération simulée sur une ligne fictive change l’écart affiché sans changer aucun chiffre existant du simulateur.

### Lot 79 : Claude, facultatif

Un outil `goals_summary` en lecture seule, transmis seulement depuis une action « Expliquer ma projection ». Cette action affiche d’abord la liste des champs transmis. Prompt : expliquer les hypothèses et leur sensibilité, sans conseil. Test de la liste autorisée des champs.

**Terminé quand** aucune autre requête ne contient d’objectif, de cible ou d’hypothèse et que Vigie reste entière sans Claude. Ce lot peut être reporté sans bloquer la livraison.

### Lot 80 : Livraison, cible 0.10.0

Recette complète du § 7, mesures comparées au lot 71, versions, fichiers de verrouillage, README (tableau « Ce qui marche »), `NOUVEAUTES.md`, installeur.

**Terminé quand** la mise à niveau fictive 0.9.0 → 0.10.0 est vérifiée et que le compte rendu distingue ce qui est livré, ce qui est conditionnel (lot 79) et les limites de couverture. Laisser la publication à l’utilisateur.

---

## 9. Critère de réussite de l’étape

Sur un portefeuille fictif : voir ce que les frais courants des ETF coûteront sur 30 ans avec une hypothèse visible, comparer chaque ETF aux fonds connus du même indice sur tous leurs critères, fixer un objectif et suivre l’écart entre la trajectoire prévue et le réel, puis mesurer l’écart à sa répartition cible, y compris après une opération simulée. Chaque chiffre indique son hypothèse, sa couverture et sa date, et rien n’y ressemble à un conseil.
