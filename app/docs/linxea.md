# Linxea : ce que contient l'export Excel (lot 138)

Document de l'étape 14 (PLAN-14). Relevé sur **un vrai export de l'utilisateur**, lu hors du dépôt : un contrat Linxea Spirit 2, un seul support, un ETF. Rien de ce fichier n'est recopié ici. Les exemples et les fichiers de `docs/linxea-samples/` sont **inventés** (`node scripts/linxea-echantillons.mjs` les refabrique).

## Verdict

L'export est une **photo du contrat**, pas une liste d'opérations. Il donne l'ISIN, les parts, la valeur de part et son jour, le montant et le prix de revient. Vigie garde chaque export comme un relevé daté et ne rejoue rien.

## Le fichier

Une feuille, « Tous les comptes ». En-têtes en ligne 1, puis une ligne par support.

| Colonne | Forme | Dans Vigie |
|---|---|---|
| `N° Contrat` | texte | reconnaît le contrat ; masqué à l'écran |
| `Produit` | texte | nom du contrat |
| `Catégorie`, `Sous-catégorie` | texte (« Fonds Actions ») | groupe : ETF et fonds, Immobilier, Fonds en euros |
| `Nom du support`, `ISIN` | texte | support |
| `Nbre de parts` | **texte**, point décimal, 6 décimales | quantité |
| `Dernière cotation` | nombre, 2 décimales | valeur de part |
| `Date` | **texte** `jj/mm/aaaa` | jour de cette valeur |
| `Somme en Compte` | nombre, 2 décimales | montant |
| `Prix de Revient Moyen` | nombre, 2 décimales | prix de revient |
| `Plus ou Moins Value` | nombre, 2 décimales | non lue : Vigie la recalcule |
| `Placement`, `Titulaire 1`, `Titulaire 2`, `Perf.%…` | texte | **non lues** : ni nom, ni performance |

Le fichier ne donne ni le total versé, ni les rachats, ni la date d'ouverture, ni les opérations, ni les frais, ni l'assureur. La date de l'export n'est que dans le nom du fichier.

## Règles de lecture

1. Les colonnes se cherchent **par leur nom**. Une colonne utile absente fait refuser le fichier.
2. Une ligne illisible fait refuser le **fichier entier**, avec son numéro.
3. **Contrôle** : parts × valeur de part doit redonner le montant. La valeur de part est arrondie au centime dans le fichier : l'écart admis est d'un demi-centime par part, plus un centime.
4. Le relevé porte la date de cotation **la plus récente** du contrat. Un fichier sans aucune date est refusé.
5. Le même support sur deux lignes reste sur deux lignes.
6. Un code qui n'est pas un ISIN valide n'est pas refusé : le support n'a simplement pas de cours.

## Pièges

- `Value::number()` du lecteur de classeur refuse les nombres écrits en texte : les parts et la date ont leur propre lecture.
- Les frais du contrat sont pris **en parts** chaque trimestre, et les revenus réinvestis en parts : une quantité qui change n'est ni une vente ni un achat.
- Le XML utilise un préfixe (`x:`), des textes dans les cellules et une `dimension` fausse (`A1`). `calamine` le lit quand même.

## Pas encore vu

La ligne d'un **fonds en euros** ou d'une **SCPI**, la gestion pilotée, un export à plusieurs contrats. Vigie accepte une ligne sans parts ni cotation si son montant est écrit ; dans les échantillons, cette forme est une supposition. À reprendre avec un vrai fichier.

## Échantillons

| Fichier | Attendu |
|---|---|
| `un-support.xlsx` | lu : la forme du vrai export |
| `complet.xlsx` | lu : deux fonds, une SCPI, un fonds en euros sans parts |
| `avant.xlsx` | un relevé plus ancien du même contrat |
| `meme-jour.xlsx` | un autre relevé du même jour que `complet.xlsx` |
| `deux-lignes.xlsx` | le même support sur deux lignes |
| `deux-contrats.xlsx` | deux contrats, chacun son relevé |
| `autre-ordre.xlsx` | colonnes dans un autre ordre, lu pareil |
| `colonne-absente.xlsx`, `montant-faux.xlsx`, `parts-illisibles.xlsx`, `date-illisible.xlsx`, `sans-date.xlsx`, `vide.xlsx`, `etranger.xlsx` | refusés |
