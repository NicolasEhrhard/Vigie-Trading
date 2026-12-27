# Plan de construction, étape 12 : un onglet par courtier

Plan du 21 décembre 2026, **validé par l'utilisateur le même jour**, avec les deux accords de la partie B (§ 7). Point de départ : `main`, une fois le Screener commité et l'étape 11 (XTB, lots 105 à 113) posée dessus, SQLite v11. Il prolonge [PLAN.md](PLAN.md) à [PLAN-11.md](PLAN-11.md). Le dernier lot numéroté est le 113.

Choix de l'utilisateur (21 décembre 2026) :

- chaque courtier est un **module**, présenté par un **onglet** en haut de la fenêtre ;
- [maquettes/onglets.html](maquettes/onglets.html) est la référence de l'écran : disposition, couleurs, textes. Les écarts voulus sont au § 2 ;
- le numéro de version est sous « Vigie », et la courbe du gain du jour reste celle de l'app.

| Partie | Résultat vérifiable | Lots | Version |
|---|---|---|---|
| **A. Les onglets** | Trade Republic, XTB et IG ont chacun leur onglet ; les pages au comptant ne changent pas | 114 à 118 | 0.14.0 |
| **B. Les pages du levier** | IG a Positions, Marge, Frais de nuit, Historique et Actualités, avec un vrai graphique | 119 à 124 | 0.15.0 |

La partie A ne dépend pas d'IG et se livre seule. **La partie B attend une première lecture réussie d'un compte IG de l'utilisateur** : la dernière tentative connue (21 décembre, `docs/ig.md`, point 15) a été refusée par IG.

---

## 0. Règles pour l'exécutant

1. Reprendre les § 0 de PLAN-5 à PLAN-11 : un commit local par lot « Lot N : titre », sur `main`, sans branche, suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`. Aucun envoi, tag ni publication.
2. **Commencer avec une copie de travail propre.** Une autre session modifie `main.ts`, `views.ts`, `state.ts` et `courtiers.ts` : ne pas démarrer avant qu'elle ait fini.
3. **Les chiffres ne changent pas.** `cargo test photographie` reste identique à chaque lot, sans réenregistrement.
4. **Rien ne s'additionne entre deux courtiers**, nulle part, y compris dans la rangée des onglets.
5. Aucun nom de courtier dans les écrans : nom, couleur, famille et accès viennent de la connexion (`ConnectionCard`).
6. **Vigie ne passe jamais d'ordre.** Tout nouvel appel à IG est un `GET`, écrit dans la liste autorisée de `docs/connecteurs.md` et vérifié par `ig/read_only.rs`.
7. Dépôt public : ni vraie réponse d'IG, ni identifiant, ni montant réel. Les essais passent par le faux serveur.
8. La maquette est figée. Son script `onglets-src/construire.mjs` reconstruit depuis le dernier commit : ne pas le relancer une fois les fichiers de l'app changés.

## 1. Ce que l'étude du code a montré

| Constat | Où | Conséquence |
|---|---|---|
| Changer de courtier relit déjà toute la page, et une réponse tardive est jetée | `followBroker` (`main.ts`), `readOf` (`api.ts`), lot 107 | Les onglets s'y branchent, sans nouveau mécanisme |
| Le sélecteur, sa tuile, le dialogue de connexion et l'espace d'un courtier vivent dans un seul fichier | `ui/courtiers.ts` | Le découper d'abord, sans rien changer à l'écran (lot 114) |
| Une carte de connexion n'a pas de gain du jour | `ConnectionCard`, `connections_list` | Nouvelle lecture à part (D4) |
| Le gain du jour d'un compte IG a été écrit, puis retiré avec l'annulation du lot 101 | `views/leverage_day.rs`, au commit `f4a7c77` | Reprendre ce calcul, sans son total général |
| Quatre positions fixes supposent une barre de 60 px | `etape2.css`, `etape4.css`, `etroit.css` | Une variable CSS, `--haut` (D3) |
| Ctrl+1 à Ctrl+6 ouvrent les pages | `VIEW_KEYS` | Les onglets prennent d'autres touches (D8) |
| Un courtier à levier n'a qu'une page, sans graphique | `SPACE_VIEWS`, `connexions/levier.ts` | Partie B |
| Le graphique est écrit pour un ISIN, et un marché IG n'en a pas | `chartView.ts`, `chart_data`, D4 de PLAN-9 | Une entrée à part pour les marchés à levier (D11) |
| Vigie ne demande aucune bougie à IG | liste autorisée d'IG | Un nouvel appel en lecture, à autoriser (D11) |
| Le stop et la limite figurent dans l'échantillon des positions, mais ne sont pas gardés | `ig/models.rs`, `lev_positions` | Migration v12 (§ 3) |
| Le type des frais de nuit chez IG est inconnu ; il est rangé en `OTHER` | `flow_of` (`broker/ig.rs`), `docs/ig.md` point 1 | Page Frais de nuit seulement s'il est reconnu avec certitude (D13) |
| Une lecture du solde par jour est gardée sans limite | `thin_balances` | La courbe du capital existe, mais seulement depuis la connexion d'IG |

## 2. Décisions de conception

### Partie A

- **D1 — Deux rangées.** La première est commune à tous : « Vigie » et sa version, les onglets, « + », la recherche, la cloche, la roue. La seconde est au courtier, teintée à sa couleur : son type (« Comptant » ou « Levier »), ses pages, son total et son gain du jour. Le contenu des pages ne bouge pas.
- **D2 — Version et gain du jour.** La version passe sous « Vigie » et y reste à toutes les largeurs. L'icône verte de mise à jour et le clic sur « Vigie » ne changent pas. Le cadre `.jour` est déplacé tel quel : même courbe, même bulle au survol, même détail au clic. Seul ajout : la courbe reste visible sous 1500 px de large.
- **D3 — Hauteur.** L'en-tête publie sa hauteur dans `--haut`. Les panneaux fixes la lisent. En plein écran, les deux rangées disparaissent comme la barre d'aujourd'hui.
- **D4 — Ce que dit un onglet.** Logo, nom, puis une seule ligne : le **gain du jour**, ou l'état s'il demande quelque chose (« Code demandé », « Confirmation attendue », « Ne répond plus », « Déconnecté », « Fichier ancien » après 30 jours). Une nouvelle commande, `brokers_day`, rend le gain de chaque connexion, chacun calculé sur ses seuls comptes. Elle est relue une fois par minute, à part de `connections_list`, qui doit rester rapide. L'onglet actif reprend le chiffre du cadre `.jour` : les deux ne se contredisent jamais. Sans gain connu, l'onglet affiche « — », jamais 0 €. Le mode discret masque les montants.
- **D5 — Ordre et place.** L'ordre se change en glissant ou par le menu, et se garde dans le réglage `ui.ordreCourtiers`, sans migration. Un nouveau courtier se place à la fin. Quand la place manque, les onglets fermés perdent leur nom, puis les derniers passent dans « +N ». L'onglet actif reste toujours visible.
- **D6 — Menu « ⋯ ».** Aussi au clic droit : comptes et fraîcheur, action utile (synchroniser, saisir le code, se connecter ou importer la suite), déplacer, puis déconnecter ou retirer, avec confirmation. Un courtier déconnecté garde son onglet, en gris, avec ses dernières données. « Retirer XTB » fait disparaître l'onglet (D10 de PLAN-11).
- **D7 — Ce qui disparaît.** Le sélecteur en haut à droite, sa tuile, et la section « Courtiers » des réglages. En plein écran, l'indicateur de connexion du ruban reste ; un clic quitte le plein écran, où les onglets disent l'état. La roue ne signale plus que la panne d'un service qui n'est pas un courtier.
- **D8 — Clavier.** Ctrl+Tab et Ctrl+Maj+Tab passent d'un courtier à l'autre ; Ctrl+1, 2, 3… ouvrent les pages dans l'ordre où la rangée les montre. Si la fenêtre native ne transmet pas Ctrl+Tab, prendre Ctrl+Page suivante et Ctrl+Page précédente, et le noter. Les onglets se parcourent aussi avec Tab et Entrée.
- **D9 — Vigie retient, par courtier, la page et le titre ouverts**, dans le réglage `ui.placeCourtiers`. Revenir sur un onglet ramène où on en était. Un titre qui n'existe plus chez ce courtier laisse la place au premier de sa liste. Les filtres par compte reviennent à « Tout ».
- **D10 — IG en attendant la partie B.** Son onglet ouvre son espace actuel, sous le nom « Positions », seule page de sa rangée. L'en-tête montre déjà le levier, la marge utilisée et le capital, lus dans `leverage_view`. Avec plusieurs comptes, un chiffre qui ne peut pas être réuni sans conversion affiche « — ».

### Partie B

- **D11 — Un vrai graphique pour IG.** `GET /prices/{epic}` rejoint la liste autorisée, en lecture seule. IG compte les points d'historique dans un quota à part, sur la semaine : **sa valeur est à relever sur le compte de l'utilisateur avant d'écrire l'écran**. Les bougies sont gardées dans la base et complétées, jamais relues en entier. Une seule série à la fois, celle affichée. Quota atteint : Vigie montre ce qu'elle a, avec sa date, et ne réessaie pas en boucle. `chartView.ts` reçoit une source de données au lieu d'appeler `chart_data` lui-même ; pour un ISIN, rien ne change. Yahoo ne remplace jamais IG : ses niveaux ne sont pas ceux du contrat.
- **D12 — Positions.** La page reprend Marchés : liste, graphique, « Mes gains ». Sur le graphique, les niveaux **Ouverture**, **Stop** et **Limite**, ces deux derniers seulement s'ils existent. Une ligne par position : deux positions sur un même marché ne sont pas fondues. À droite s'ajoutent capital, gains en cours, marge, disponible et exposition, avec « L'exposition n'est pas ton argent. » Fiche et Simuler sont absents.
- **D13 — Frais de nuit.** La page n'apparaît que si le type des frais a été vu sur un vrai compte et ajouté à `flow_of`. Vigie montre la somme par mois, et par marché quand l'opération le nomme. Le nombre de nuits de la maquette n'est affiché que si IG le donne. Rien n'est estimé.
- **D14 — Marge.** Capital, marge utilisée, disponible, exposition par marché, et la perte si tous les marchés vont contre toi de 1, 2 et 5 %. Le texte dit que c'est un calcul simple, sans les stops. Aucune annonce de clôture forcée : Vigie ne connaît pas la règle appliquée au compte.
- **D15 — Historique.** Les positions fermées, par mois : sens, ouverture, clôture, durée, résultat. La période couverte est écrite. La phrase sur l'impôt reste celle du D7 de PLAN-9.
- **D16 — Actualités d'IG.** Les nouvelles générales du marché seulement : un marché IG n'a pas de nouvelles à lui (D4 de PLAN-9).
- **D17 — Périodes.** « Cette semaine », « Ce mois-ci » et la courbe du capital viennent des soldes gardés chaque jour, dépôts et retraits retirés. Une période plus longue que ce que Vigie a lu n'est pas affichée, et la date de départ est dite.

### Écarts voulus avec la maquette

| Dans la maquette | Dans l'app | Pourquoi |
|---|---|---|
| Pas de page Screener | Page de plus pour Trade Republic seulement, décidée par la capacité `livePrices` | Choix de l'utilisateur, 21 décembre |
| « Suivis » chez IG | Absent | IG ne donne ici que les marchés détenus, et sa liste de suivi n'est pas lue (D8 de PLAN-9) |
| Filtres « Spread » et « CFD » toujours là | Seulement si les deux comptes existent | Même règle que D8 de PLAN-11 |
| « 2 € par point » | La taille telle qu'IG la donne | Le sens exact de la taille reste à confirmer selon le marché |
| Volume sur le graphique d'IG | Seulement si IG le donne | Pas de volume inventé |
| Boursobank, Kraken, eToro… | Absents | C'étaient des exemples |

## 3. Base de données

**Partie A : aucune migration.** L'ordre des onglets et la page de chaque courtier sont des réglages.

**Partie B : migration v12**, en une transaction ; si elle échoue, la base reste en v11. Une base v12 ne s'ouvre plus avec une Vigie plus ancienne : NOUVEAUTES le dit.

| Changement | Contenu |
|---|---|
| `lev_positions` | colonnes `stop_level` et `limit_level`, vides par défaut |
| Nouvelle `lev_candles` | `epic`, unité, instant, ouverture, haut, bas, clôture, volume (peut manquer) ; clé `epic`, unité et instant |

## 4. Les lots

### Partie A

*Lots 114 à 118 faits le 22 décembre 2026 (116 et 117 en un seul commit), commencés avant la fin de l'étape 11 à la demande de l'utilisateur. Suivi : `app/docs/a-valider.md`.*

**Lot 114 — Découper sans rien changer.** `ui/courtiers.ts` devient quatre fichiers : la connexion choisie, le dialogue, l'espace, le sélecteur. L'écran est identique avant et après.

**Lot 115 — Le gain du jour par courtier.** Commande `brokers_day`, calcul d'IG repris de `leverage_day.rs`, tests de cloisonnement. Rien ne s'affiche encore.

**Lot 116 — Les deux rangées.** `index.html`, nouveau `styles/onglets.css`, `--haut`, version sous « Vigie », teinte du courtier, en-tête d'IG (D10). Nouveau `ui/onglets.ts` : logo, nom, seconde ligne, clic, « + ». Le sélecteur, sa tuile et la section des réglages partent.

**Lot 117 — Le reste des onglets.** Menu, glisser, manque de place, clavier, mémoire par courtier, états, bandeau de fraîcheur sous la nouvelle rangée, premier lancement.

**Lot 118 — Livraison de la partie A.** Recette (§ 5), captures dans `docs/captures/etape12/`, mesures, `NOUVEAUTES.md`, version 0.14.0. L'essai dans la fenêtre native et la décision de publier reviennent à l'utilisateur.

### Partie B

*Pas commencée : elle attend une lecture réussie d'un compte IG (lot 119).*

**Lot 119 — Lire un vrai compte.** L'utilisateur connecte son compte démo, puis réel. Relever dans `docs/ig.md` les types d'opération, le sens de la taille, le stop et la limite, la forme des bougies et le quota d'historique. **Arrêt et retour vers l'utilisateur** si IG refuse encore la lecture, ou si le quota ne permet pas un graphique.

**Lot 120 — Garder ce qui manque.** Migration v12, stop et limite, appel `GET /prices/{epic}` et sa liste autorisée, bougies gardées, faux serveur complété.

**Lot 121 — Positions.** Source de données dans `chartView.ts`, commande des bougies à levier, liste, niveaux, compte à droite, périodes.

**Lot 122 — Marge et Historique.** Calculs en Rust, fonctions pures et testées ; les deux pages. *La page Historique est faite le 22 décembre 2026, avant les lots 119 à 121, à la demande de l'utilisateur ; elle reste à confronter à un vrai compte. La page Marge est faite le 27 décembre 2026 (`app/docs/a-valider.md`).*

**Lot 123 — Frais de nuit et Actualités.** D13 et D16. Sans type de frais certain, la page Frais de nuit n'est pas livrée, et c'est dit.

**Lot 124 — Livraison de la partie B.** Photographie d'IG complétée à côté des autres, recette, mesures, version 0.15.0.

## 5. Vérifications

À chaque lot : `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` complet, photographies existantes identiques.

- **Fidélité** : banc d'essai `scripts/etape12.html`, aux chiffres inventés, comparé à la maquette à 1600, 1440, 1280 et 1200 px, en sombre et en clair. Marchés d'abord.
- **Gain du jour** : mêmes dimensions qu'avant, bulle au survol, détail au clic, courbe absente, gain négatif.
- **Cloisonnement** : passer vite d'un onglet à l'autre avec des réponses retardées ; jamais un chiffre de l'un chez l'autre, y compris dans la rangée des onglets.
- **Onglets** : 0, 1, 3 et 8 courtiers ; ordre gardé après redémarrage ; chaque état ; retrait du dernier courtier ; clavier seul.
- **Panneaux fixes** : alertes, réglages, Claude, « Mes gains » en fenêtre étroite, plein écran, dialogues.
- **Lecture seule d'IG** (partie B) : un chemin absent de la liste autorisée fait échouer le test.
- **Quota d'IG** (partie B) : dépassement simulé ; aucune boucle, dernières bougies datées.
- **Migration v12** (partie B) : v11 vers v12 sans perte, échec en route sans effet, base v13 refusée.
- **Mesures** : changement d'onglet avec le cache sous 300 ms ; `connections_list` sous 20 ms ; `brokers_day` mesurée avec trois courtiers.

## 6. Hors de cette étape

Courtiers crypto et courtiers mixtes (« Comptant / Levier » dans un même onglet), total réunissant plusieurs courtiers, liste de suivi et recherche de marchés chez IG, flux en continu d'IG, impôt sur les comptes à levier.

## 7. Ce qu'il faut de l'utilisateur

1. ~~Valider ce plan~~ : **fait le 21 décembre 2026**, avec deux accords pour la partie B : la lecture des bougies chez IG (`GET /prices/{epic}`, sans aucun ordre) et la migration v12.
2. Pour le lot 119 : connecter lui-même son compte IG dans Vigie. L'exécutant n'utilise jamais ses identifiants.
3. Essayer la 0.14.0 dans la vraie fenêtre avant toute publication.
