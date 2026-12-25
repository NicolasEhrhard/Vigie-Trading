# Mesures de la version installée

2026-11-30. Version 0.1.0, installée par `Mon suivi_0.1.0_x64-setup.exe` dans `%LOCALAPPDATA%\Mon suivi`.

| Mesure | Objectif | Résultat | Verdict |
|---|---|---|---|
| Lancement → données en cache affichées | < 1,5 s | 0,54 s (médiane de 5 lancements ; 0,53 à 0,55 s) | atteint |
| Changement de titre déjà en cache | < 150 ms | médiane 74 à 80 ms ; **3 changements sur 40 au-dessus de 150 ms** (au plus 176 ms) | **non atteint pour tous les titres** |
| Mémoire après 10 minutes | < 200 Mo | 174 à 187 Mo (7 processus) | atteint |

## Méthode

- **Lancement :** chronométré depuis le démarrage du processus (et non depuis le double-clic) jusqu'à la liste, aux totaux, aux gains et au graphique affichés. Un inspecteur local était attaché à la fenêtre.
- **Changement de titre :** deux passages sur les 20 autres titres ayant un graphique, unité « Jour », période « 6M ». Chronométré du clic jusqu'à deux rafraîchissements d'écran après la création du nouveau graphique, ce qui majore un peu le résultat.
  - 1er passage : médiane 80 ms, de 38 à 176 ms, 2 au-dessus de 150 ms (le plus lent : un titre de la liste).
  - 2e passage : médiane 74 ms, de 34 à 156 ms, 1 au-dessus de 150 ms (le plus lent : un autre titre de la liste).
- **Mémoire :** processus « Mon suivi » et ses processus WebView2, plage de travail privée (la colonne « Mémoire » du Gestionnaire des tâches), 3 relevés entre 609 et 631 s après le lancement, fenêtre non réduite. En comptant aussi la mémoire partagée dans chaque processus, la somme est d'environ 525 Mo.

## Piste non vérifiée

La règle de sécurité du § 7.2 oblige l'application à utiliser le canal de repli entre l'écran et le cœur (voir `blocages.md`, lot 11). Les titres les plus lents pourraient en souffrir. Rien n'a été optimisé.

## Décision de l'utilisateur

2026-11-30 : l'écart sur le changement de titre est accepté. L'application reste telle quelle.

## Étape 2

2026-12-01. Version 0.2.0. L'installeur a été construit (`npm run tauri build`) mais **ni installé ni lancé** : les mesures « dans l'application » restent à faire.

| Mesure | Objectif | Résultat | Verdict |
|---|---|---|---|
| Ouverture de la vue Bilan, données en cache | < 300 ms | cœur seul : 4,3 ms (médiane, tous les comptes) ; écran à mesurer | à mesurer |
| Ouverture d'une fiche déjà consultée | < 300 ms | cœur seul : 5,6 ms en médiane, 12,4 ms au plus ; écran à mesurer | à mesurer |
| Mémoire après 10 minutes, dont une analyse Claude | < 250 Mo | non mesurée | à mesurer |
| Lancement → données en cache affichées (0.1.0 : 0,54 s) | au plus 0,59 s (+10 %) | non mesuré | à mesurer |
| Changement de titre déjà en cache (0.1.0 : médiane 74 à 80 ms) | au plus 81 à 88 ms (+10 %) | non mesuré | à mesurer |
| Mémoire après 10 minutes, sans analyse (0.1.0 : 174 à 187 Mo) | au plus 191 à 206 Mo (+10 %) et < 200 Mo | non mesurée | à mesurer |

### Installeur

| Fichier (dans `app\src-tauri\target\release\bundle\`) | Taille | 0.1.0 |
|---|---|---|
| `nsis\Vigie_0.2.0_x64-setup.exe` | 5 625 593 octets (5,36 Mio) | 5 225 479 octets (+7,7 %) |
| `msi\Vigie_0.2.0_x64_en-US.msi` | 9 363 456 octets (8,93 Mio) | 8 749 056 octets (+7,0 %) |

### Temps des commandes (cœur Rust seul)

Programme de test temporaire (non commité), compilé comme la version publiée, sur une **copie** de la base réelle, supprimée ensuite : 213 opérations, 44 titres, 148 816 bougies. Chaque temps comprend la lecture de la base, le calcul et la mise en JSON. Il ne comprend ni le passage du cœur à l'écran, ni le dessin.

| Commande | Mesures | Médiane | Plus long |
|---|---|---|---|
| `bilan_get`, tous les comptes (25 Ko de JSON) | 11 | 4,3 ms | 4,9 ms |
| `bilan_get`, PEA / CTO / Crypto | 11 chacun | 3,2 / 3,8 / 3,1 ms | 4,2 ms |
| Fiche : `instrument_sheet` + `technical_sheet` + `news_list` | 21 titres, 5 fois chacun | 5,6 ms | 12,4 ms |
| dont `instrument_sheet` | 21 titres | 3,1 ms | 4,5 ms |
| dont `technical_sheet` (jusqu'à 6 915 bougies par jour et 17 519 à l'heure) | 21 titres | 2,2 ms | 8,6 ms |
| `tax_year` 2026 | 11 | 2,9 ms | 3,4 ms |

Limites :
- `benchmark_curve` n'est pas mesurée : aucun cours d'indice n'est encore en cache.
- La base ne contient pas encore de fiche détaillée ni d'actualités (aucune synchronisation depuis le passage en version 2), et aucun cours en direct n'était chargé.
- La fiche envoie à l'écran jusqu'à **1,85 Mo** de JSON (tout l'historique par jour). L'application passe par le canal de repli entre le cœur et l'écran (voir `blocages.md`, lot 11) : c'est le premier point à mesurer dans la vraie fenêtre.

### Passage de la base en version 2

La base réelle est **déjà** en version 2 (probablement depuis le relevé du lot 15, dont le programme ouvre la base). La mise à niveau a donc été rejouée sur une base en version 1 reconstituée avec les données de la copie : 5,6 ms, les 13 tables gardent le même nombre de lignes et le même contenu (hors `instruments.updated_at`, remis à 1 volontairement), 17 tables ensuite, aucune clé étrangère cassée.

## Étape 4, référence (0.3.9)

2026-12-03. Version 0.3.9 installée dans `%LOCALAPPDATA%\Vigie`, connectée. Ce sont les premières mesures « dans l'application » depuis l'étape 2 ; les objectifs sont les siens.

| Mesure | Objectif | Résultat | Verdict |
|---|---|---|---|
| Lancement → données en cache affichées | < 1,5 s et au plus 0,59 s | 0,67 s (médiane de 5 lancements ; 0,60 à 0,69 s) | **au plus 0,59 s : non atteint** |
| Changement de titre déjà en cache | médiane au plus 81 à 88 ms ; < 150 ms | médiane 64 à 68 ms ; **3 changements sur 40 au-dessus de 150 ms** (au plus 224 ms) | médiane atteinte ; **non atteint pour tous les titres** |
| Ouverture de la vue Bilan, données en cache | < 300 ms | 50 ms (médiane de 11 ; 47 à 69 ms) | atteint |
| Ouverture d'une fiche déjà consultée | < 300 ms | médiane 129 ms (105 ouvertures ; 48 à 337 ms) ; 2 au-dessus de 300 ms | atteint en médiane |
| Mémoire après 10 minutes, sans analyse | au plus 191 à 206 Mo et < 200 Mo | 258 à 265 Mo (7 processus) | **non atteint** |
| Mémoire après 10 minutes, dont une analyse Claude | < 250 Mo | 262 à 270 Mo (7 processus) | **non atteint** |

La console affiche **`IPC custom protocol failed`** : l'application passe par le canal de repli.

### Méthode

Programme hors du dépôt (`%USERPROFILE%\Documents\GitHub\mesures-vigie\mesures.mjs`, sans dépendance), qui lance la version installée et s'y attache par le protocole de débogage de Chrome (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`). Il met l'écran sur « Marchés », unité « Jour », période « 6M », et rend les réglages d'écran à la fin.

- **Lancement :** depuis le démarrage du processus jusqu'à la liste, aux totaux, aux gains et au graphique affichés, plus deux rafraîchissements d'écran. Aucun des 5 lancements n'était déjà affiché au moment de l'attachement.
- **Changement de titre :** deux passages sur 20 autres titres ayant un graphique. Du clic jusqu'à deux rafraîchissements d'écran après la création du nouveau graphique.
  - 1er passage : médiane 68 ms, de 26 à 224 ms, 2 au-dessus de 150 ms.
  - 2e passage : médiane 64 ms, de 27 à 217 ms, 1 au-dessus de 150 ms.
- **Bilan :** du clic sur l'onglet jusqu'au tableau des positions redessiné, plus deux rafraîchissements. La courbe de l'indice de comparaison n'est pas attendue. La première ouverture après le lancement n'est pas comptée.
- **Fiche :** 21 titres, 5 fois chacun, après une première consultation non comptée, toujours en passant d'un titre à un autre. Du clic sur « Fiche » jusqu'au nom, au tableau des unités de temps, à la position et au graphique principal affichés, plus deux rafraîchissements. Les actualités ne sont pas attendues. Médiane par titre : de 52 à 295 ms.
- **Mémoire :** même calcul qu'à la version 0.1.0 (plage de travail privée du processus et de ses processus WebView2), 3 relevés entre 609 et 631 s, fenêtre non réduite. En comptant aussi la mémoire partagée : environ 590 Mo. Sans analyse, aucun inspecteur n'était attaché.
- **Analyse Claude :** une analyse d'un titre (accès par abonnement, 79 s), lancée une quinzaine de secondes après le démarrage.

### Limites

- La mémoire n'a été mesurée qu'**une fois** dans chaque cas (un lancement, 3 relevés). La cause de l'écart avec la 0.1.0 n'a pas été cherchée.
- La mémoire avec analyse est celle **après** l'analyse, à 10 minutes : le pic pendant l'analyse n'a pas été relevé.
- Le reste de l'activité de l'ordinateur pendant les mesures n'a pas été contrôlé.

## Étape 4, canal rapide

2026-12-03. La règle de sécurité autorise `ipc:` et `http://ipc.localhost` (PLAN-4 § 5.1). Version construite (numéro encore 0.3.9), installée par-dessus la 0.3.9 sur le même ordinateur, mesurée avec le même programme et la même méthode. Les objectifs sont ceux de l'étape 2.

La console n'affiche **plus** `IPC custom protocol failed`.

| Mesure | Objectif | 0.3.9 | Canal rapide | Verdict |
|---|---|---|---|---|
| Lancement → données en cache affichées (médiane de 5) | < 1,5 s et au plus 0,59 s | 665 ms (595 à 689) | 661 ms (657 à 694) | **au plus 0,59 s : non atteint** |
| Changement de titre, 1er passage (médiane) | au plus 81 à 88 ms | 68 ms (26 à 224) | 53 ms (20 à 173) | atteint |
| Changement de titre, 2e passage (médiane) | au plus 81 à 88 ms | 64 ms (27 à 217) | 52 ms (21 à 148) | atteint |
| Changements de titre au-dessus de 150 ms | aucun | 3 sur 40 | 1 sur 40 | **non atteint** |
| Ouverture du Bilan (médiane de 11) | < 300 ms | 50 ms (47 à 69) | 34 ms (26 à 50) | atteint |
| Ouverture d'une fiche déjà consultée (médiane de 105) | < 300 ms | 129 ms (48 à 337) | 64 ms (32 à 148) | atteint |
| Fiches au-dessus de 300 ms | — | 2 sur 105 | aucune | — |
| Mémoire après 10 minutes, sans analyse | au plus 191 à 206 Mo et < 200 Mo | 258 à 265 Mo | 224 à 232 Mo | **non atteint** |
| Mémoire après 10 minutes, dont une analyse Claude | < 250 Mo | 262 à 270 Mo | 221 à 232 Mo (analyse de 69 s) | atteint |

**Fiche :** l'ouverture est sous 300 ms en médiane, l'allègement conditionnel du § 5.1 n'est donc **pas** fait.

Limites : les mêmes que pour la référence. En particulier, une seule mesure de mémoire dans chaque cas : l'écart avec la référence n'est pas forcément dû en entier au canal rapide.

## Étape 4, risque (lot 40)

2026-12-03. `bilan_get` avec le calcul du risque. Même méthode qu'à l'étape 2 : programme de test temporaire (non commité), compilé comme la version publiée, sur une **copie** de la base réelle, supprimée ensuite. Chaque temps comprend la lecture de la base, le calcul et la mise en JSON.

| Périmètre | Mesures | Médiane | Plus long | JSON |
|---|---|---|---|---|
| Tous les comptes | 11 | 12,0 à 13,3 ms | 16,8 ms | 31 Ko |
| PEA | 11 | 7,4 à 9,0 ms | 11,3 ms | 14 Ko |
| CTO | 11 | 10,5 à 11,7 ms | 13,0 ms | 23 Ko |
| Crypto | 11 | 7,0 à 7,9 ms | 11,5 ms | 17 Ko |

Médianes de deux passages. Limite du lot : 50 ms. **Respectée** : le risque reste dans `bilan_get`, sans commande `risk_get`.

Limites : aucun cours en direct n'était chargé ; les temps ne comprennent ni le passage à l'écran ni le dessin.

## Étape 4, installeur (0.4.0)

2026-12-04, `npm run tauri build`.

| Fichier (dans `app\src-tauri\target\release\bundle\`) | Taille | 0.2.0 |
|---|---|---|
| `nsis\Vigie_0.4.0_x64-setup.exe` | 5 523 916 octets (5,27 Mio) | 5 625 593 octets (−1,8 %) |
| `msi\Vigie_0.4.0_x64_en-US.msi` | 7 487 488 octets (7,14 Mio) | 9 363 456 octets (−20,0 %) |

## Étape 5, état initial (lot 47)

2026-12-14, `main` `aaaecfc` (Vigie 0.7.3, SQLite v4). Vérifications de départ : `cargo fmt`, `clippy` sans avertissement, 318 tests passés (4 ignorés), `tsc` et `npm run build` sans erreur. JS 465 Ko (156 Ko compressé), CSS 84 Ko.

Jeu fictif du PLAN-5 § 7.2 (100 lignes, 10 000 mouvements, 30 fonds de 1 000 lignes, cinq ans de cours), compilé comme la version publiée, une mesure après amorçage puis 20 répétitions. `cargo test --release mesures_etape5 -- --ignored --nocapture`.

| Mesure (calcul et JSON, sans l'écran) | Médiane | 95e centile |
|---|---|---|
| `bilan_get`, tous les comptes | 192,5 ms | 242,1 ms |

Taille SQLite du jeu : 18,2 Mo.

Cibles du § 7.2 retenues : aperçu des scénarios < 100 ms, choc sur données en mémoire < 250 ms, première lecture d'une vue locale < 1 s. Mémoire et temps d'écran non mesurés : ils demandent l'application installée.

## Étape 5, première livraison (lot 60, 0.8.0)

2026-12-14, même jeu fictif, même machine, mêmes conditions qu'au lot 47.

| Mesure (calcul, sans l'écran) | Médiane | 95e centile | Cible |
|---|---|---|---|
| `bilan_get`, tous les comptes (lot 47 : 192,5 / 242,1 ms) | 173,3 ms | 180,9 ms | pas de régression : atteint |
| Aperçu des scénarios | < 0,001 ms | < 0,001 ms | < 100 ms : atteint |
| Lecture avant un choc (lignes, fiches, 30 compositions de 1 000 lignes) | 66,5 ms | 70,7 ms | — |
| Choc sur données en mémoire | 7,7 ms | 8,2 ms | < 250 ms : atteint |
| Exposition par société et secteur | 13,6 ms | 14,5 ms | < 1 s : atteint |

Taille SQLite : 18,3 Mo (18,2 au lot 47), 20,5 Mo avec les 30 compositions importées.

Non mesurés : mémoire, lancement, temps d'écran (ils demandent l'application installée). Aucun appel réseau dans ces calculs ; rien de nouveau n'est téléchargé au lancement.

### Installeur (0.8.0, `npm run tauri build`)

| Fichier (dans `app\src-tauri\target\release\bundle\`) | Taille | 0.4.0 |
|---|---|---|
| `nsis\Vigie_0.8.0_x64-setup.exe` | 6 005 787 octets (5,73 Mio) | 5 523 916 octets (+8,7 %) |
| `msi\Vigie_0.8.0_x64_en-US.msi` | 8 208 384 octets (7,83 Mio) | 7 487 488 octets (+9,6 %) |

## Étape 5, seconde livraison (lot 66, 0.9.0)

2026-12-14, même jeu fictif et même machine.

| Mesure (calcul, sans l'écran) | Médiane | 95e centile | Cible |
|---|---|---|---|
| `bilan_get`, tous les comptes (lot 60 : 173,3 / 180,9 ms ; lot 47 : 192,5 / 242,1 ms) | 186,6 ms | 194,9 ms | sous la mesure du lot 47 |
| Choc sur données en mémoire | 8,6 ms | 10,7 ms | < 250 ms : atteint |
| Exposition par société et secteur | 14,3 ms | 17,6 ms | < 1 s : atteint |
| Lecture avant un choc | 70,4 ms | 75,9 ms | — |
| Synthèse « Depuis ta dernière visite » | 45,5 ms | 48,8 ms | < 1 s : atteint |

Taille SQLite : 20,6 Mo. La synthèse n'est lue que si sa tuile est affichée.

### Installeur (0.9.0)

| Fichier (dans `app\src-tauri\target\release\bundle\`) | Taille | 0.8.0 |
|---|---|---|
| `nsis\Vigie_0.9.0_x64-setup.exe` | 6 138 849 octets (5,85 Mio) | 6 005 787 octets (+2,2 %) |
| `msi\Vigie_0.9.0_x64_en-US.msi` | 8 413 184 octets (8,02 Mio) | 8 208 384 octets (+2,5 %) |

## Étape 7, lot 81 (état initial, 0.10.0)

2026-12-18, jeu fictif de PLAN-5 § 7.2 (`bilan_mesures::fill`), même machine, `cargo test --release mesures_etape7 -- --ignored --nocapture`. À comparer au lot 88 : écart toléré de 10 %.

| Mesure | Médiane | 95e centile |
|---|---|---|
| Ouverture de la base, sans migration (v8) | 1,6 ms | 1,9 ms |
| `bilan_get`, tous les comptes | 173,9 ms | 189,1 ms |
| `bilan_get`, première lecture | 187,1 ms | — |
| Fiscalité 2026 (`compute`) | 18,1 ms | 20,2 ms |
| Fiscalité 2026, première lecture | 20,5 ms | — |
| Synchronisation des opérations rejouée depuis `export.csv` (lecture, écriture) | 15,6 ms | 16,3 ms |

Temps de migration v8 → v9 : à mesurer au lot 82 sur la copie du jeu en v8 (`VIGIE_MESURES_V8`).
Suite de tests : 383 passent, 5 ignorés ; la photographie (`cargo test photographie`) prend 1,5 s.

## Étape 7, lot 82 (migration v9)

2026-12-18, même jeu et même machine, `cargo test --release mesures_etape7 -- --ignored --nocapture`. Le test sépare maintenant la création d'une base vierge du reste de la synchronisation rejouée ; le code du lot 81 a été remesuré avec ce même test (copie de travail temporaire, supprimée ensuite).

| Mesure | Lot 81 | Lot 82 | Écart |
|---|---|---|---|
| Migration v8 → v9 de la copie du jeu (ouverture comprise) | — | 45 à 52 ms (trois essais : 41,5 ; 45,0 ; 48,7 ; un quatrième : 52,2) | — |
| `bilan_get`, médiane | 163,7 ms | 166,1 ms | +1,5 % |
| `bilan_get`, première lecture | 163,8 ms | 186,3 ms | +13,7 % (bruit : 170 à 186 ms selon l'essai) |
| Fiscalité 2026, médiane | 17,4 ms | 17,5 ms | +0,6 % |
| Création d'une base vierge (schéma et toutes les migrations) | 10,7 ms | 17,0 ms | +6,3 ms |
| Synchronisation rejouée depuis `export.csv`, création de la base comprise | 16,1 ms | 22,4 ms | +6,3 ms |
| Synchronisation rejouée, lecture et écriture seules (total moins création) | 5,4 ms | 5,4 ms | 0 % |

Lecture : la migration coûte une cinquantaine de millisecondes, une fois. Les 6,3 ms de plus du total de la synchronisation rejouée sont ceux de la création d'une base vierge (la 9e migration ajoute des renommages et une reconstruction de `app_errors`), qui n'a lieu qu'au premier lancement. La lecture et l'écriture des opérations n'ont pas bougé. La mesure du lot 81 (15,6 ms) a été prise avant ce découpage ; 16,1 ms est la remesure du même code.

## Étape 7, lot 84 (connecteur)

2026-12-18, même jeu, même machine, `cargo test --release mesures_etape7 -- --ignored --nocapture`.

| Mesure | Lot 82 | Lot 84 |
|---|---|---|
| `bilan_get`, médiane | 166,1 ms | 163,6 ms |
| Fiscalité 2026, médiane | 17,5 ms | 17,9 ms |
| Migration v8 → v9 (ouverture comprise) | 45 à 52 ms | 43,6 ms |
| Synchronisation rejouée (création de base comprise) | 22,4 ms | 22,5 ms |
| Création d'une base vierge | 17,0 ms | 17,6 ms |

La lecture et l'écriture de la synchronisation rejouée passent donc par le connecteur en 4,9 ms (5,4 ms avant) : le détour par `BrokerOperation` ne coûte rien de mesurable.

## Étape 7, lot 88 (livraison 0.10.1)

2026-12-18, même jeu fictif (PLAN-5 § 7.2), même machine, version compilée, `cargo test --release mesures_etape7 -- --ignored --nocapture`, sans autre charge. Écart toléré par rapport au lot 81 : 10 %.

| Mesure | Lot 81 (0.10.0) | Lot 88 (0.10.1) | Écart |
|---|---|---|---|
| `bilan_get`, médiane (95e centile) | 173,9 ms (189,1) | 162,1 ms (172,1) | −6,8 % |
| `bilan_get`, première lecture | 187,1 ms | 176,8 ms | −5,5 % |
| Fiscalité 2026, médiane (95e centile) | 18,1 ms (20,2) | 17,9 ms (19,5) | −1,1 % |
| Fiscalité 2026, première lecture | 20,5 ms | 19,3 ms | −5,9 % |
| Synchronisation rejouée, lecture et écriture seules (total moins création) | 5,4 ms | 5,4 ms (22,0 − 16,6) | 0 % |
| Création d'une base vierge | 10,7 ms | 16,6 ms (95e : 17,0) | +5,9 ms, une fois, au premier lancement |
| Migration v8 → v9 de la copie du jeu (ouverture comprise) | — | 43,4 ms (essais de la journée : 41,9 à 45,0) | — |

Lecture : tout est dans les 10 %, et plutôt en dessous. La création d'une base vierge est plus lente parce qu'il y a une migration de plus à jouer, ce qui n'arrive qu'une fois.

À noter sur le chemin : après le lot 86 la fiscalité mesurait 19,8 à 20,1 ms (+14 % sur la remesure du lot 81, 17,4 ms), au-delà de la tolérance. La cause était le filtre `accounts.family = 'CASH'` écrit comme une jointure : SQLite changeait le plan de `movements` (parcours par l'index des ISIN puis recherche du compte, 12,3 → 14,6 ms isolée) et de `tax_operations` (parcours par l'index de l'identifiant). Les deux requêtes filtrent maintenant par `account_id IN (SELECT id FROM accounts WHERE family = 'CASH')`, qui garde le plan d'avant ; la fiscalité est revenue à 17,9 – 18,9 ms. Les autres requêtes de calcul joignaient déjà `accounts` pour le type de compte et gardent la jointure.

## Étape 8, lot 89 (état de départ)

2026-12-18, `main` après `d875ec2`, Vigie 0.10.1, SQLite v9. `rustc 1.100.1`, `node v26.13.1`.

| Mesure | Valeur |
|---|---|
| `cargo test` | 421 passés, 6 ignorés ; 6,6 s de tests, 10 s avec la compilation à chaud |
| `npx tsc --noEmit` | 2,2 s |

Les mesures de `connections_list` et de la recherche locale (§ 7.3) arrivent aux lots 90 et 91 ; celles du lot 88 sont la référence des 10 % tolérés.

## Étape 8, lot 95 (livraison 0.11.0)

2026-12-18, même jeu fictif (PLAN-5 § 7.2, `bilan_mesures::fill`), même machine, version compilée, sans autre charge (aucune Vigie de développement ouverte). `cargo test --release mesures_etape7 -- --ignored --nocapture` puis `cargo test --release mesures_etape8 -- --ignored --nocapture`. Écart toléré par rapport au lot 88 : 10 %.

| Mesure | Lot 88 (0.10.1) | Lot 95 (0.11.0) | Écart |
|---|---|---|---|
| `bilan_get`, médiane (95e centile) | 162,1 ms (172,1) | 165,6 ms (173,5) | +2,2 % |
| `bilan_get`, première lecture | 176,8 ms | 179,9 ms | +1,8 % |
| Fiscalité 2026, médiane (95e centile) | 17,9 ms (19,5) | 18,0 ms (19,4) | +0,6 % |
| Fiscalité 2026, première lecture | 19,3 ms | 20,6 ms | +6,7 % |
| Création d'une base vierge | 16,6 ms (95e : 17,0) | 16,9 ms (95e : 17,5) | +1,8 % |
| Synchronisation rejouée (lecture et écriture, création comprise) | 22,0 ms | 22,2 ms (95e : 22,7) | +0,9 % |
| Ouverture d'une base sans migration | — | 1,5 ms (95e : 1,8) | — |

Mesures nouvelles de l'étape (§ 7.3), même jeu :

| Mesure | Médiane | 95e centile | Plafond |
|---|---|---|---|
| `connections_list` | 7,6 ms | 8,5 ms | 20 ms |
| Recherche locale « titre fictif » (20 résultats) | 0,5 ms | 0,5 ms | 50 ms |
| Recherche locale « Titre fictif 4 » (19 résultats) | 0,4 ms | 0,5 ms | 50 ms |
| Recherche locale « xx0000000042 » (1 résultat) | 0,1 ms | 0,2 ms | 50 ms |

Lecture : tout est dans les 10 % (le plus fort écart, +6,7 %, est la première lecture de la fiscalité, une seule mesure de 20 ms : la médiane sur 20 répétitions ne bouge pas, +0,6 %) et sous les plafonds. `connections_list` lit les comptes et les cours comme le portefeuille, d'où ses 7,6 ms ; il est appelé à l'ouverture, à chaque `connections-changed` et toutes les 15 secondes par la barre du haut.

Remarque : la référence est celle du lot 88, mesurée il y a quelques heures sur cette machine. Je n'ai pas remesuré le code du lot 88 dans une copie de travail ; les écarts de quelques pour cent sont dans le bruit habituel d'une machine de bureau.

## Étape 9, lot 103 (livraison 0.12.0)

2026-12-21, même jeu fictif (PLAN-5 § 7.2, `bilan_mesures::fill`), version compilée, `cargo test --release mesures_etape7`, `mesures_etape8`, `mesures_etape9 -- --ignored --nocapture`. SQLite v10.

**Les mesures de ce jour sont plus lentes que celles du lot 95 sur le même code.** Pour ne pas conclure à tort, j'ai reconstruit la 0.11.0 (commit `e99ce28`, un `git worktree` hors du dépôt, effacé depuis) et je l'ai remesurée dans la même heure, sur la même machine, qui n'était pas au repos (d'autres programmes ouverts : charge processeur d'environ 30 %). Les passes de la 0.12.0 sont celles de la même heure ; elles varient d'une passe à l'autre de ±10 %.

| Mesure | Lot 95 (0.11.0, 18/12) | 0.11.0 remesurée (21/12) | 0.12.0 (passes du 21/12) | Écart 0.12.0 / 0.11.0 du jour |
|---|---|---|---|---|
| `bilan_get`, médiane | 165,6 ms | 184,5 ms | 181,1 à 201,0 ms | −2 % à +9 % |
| Fiscalité 2026, médiane | 18,0 ms | 21,7 ms | 20,4 à 22,6 ms | −6 % à +4 % |
| Création d'une base vierge, médiane | 16,9 ms | 18,7 ms | 18,4 à 21,9 ms | −2 % à +17 % |
| Synchronisation rejouée (lecture et écriture), médiane | 22,2 ms | 24,5 ms | 25,1 à 27,8 ms | +2 % à +13 % |
| `connections_list`, une connexion, médiane | 7,6 ms | 9,0 ms | 8,5 ms | −6 % |

Lecture : sur le même jour, rien ne bouge de façon systématique. Les chiffres du lot 95 ne sont pas retrouvables ce jour-là (+10 à +20 % pour les deux versions), et une passe isolée peut monter à +17 % ou +13 % (création de base, synchronisation) sans que le code ait changé de chemin : les lots 96 à 102 n'ajoutent aucune lecture ni écriture à ces calculs (la photographie est identique à chaque lot). La création d'une base vierge joue une migration de plus (v10, six tables) : environ 1 ms de plus, une fois au premier lancement. **À refaire sur une machine au repos si tu veux une mesure plus nette.**

Une passe a mesuré le double (`bilan_get` 424 à 443 ms) pendant une compilation et une activité du poste : écartée, notée ici.

Mesures nouvelles de l'étape (§ 7.3), même jeu, avec une connexion IG (un compte, une position, 600 lectures du jour) :

| Mesure | Médiane | 95e centile | Plafond |
|---|---|---|---|
| `connections_list`, deux connexions | 8,5 à 9,1 ms | 9,6 à 9,9 ms | 20 ms |
| `leverage_view` (compte, positions, gains) | 0,1 ms | 0,1 à 0,3 ms | — |
| `portfolio_summary` ALL, avec IG et ses onglets | 9,6 à 10,9 ms | 10,4 à 12,8 ms | — |
| `portfolio_summary` CTO (sans IG) | 8,9 à 9,3 ms | 10,2 à 10,9 ms | — |

Lecture : l'ajout d'IG (capital, gain du jour par ses 600 lectures, détail par connexion) coûte environ 1 ms sur le résumé de la barre du haut, qui est demandé à chaque changement de cours.

## Étape 12, lot 118 (un onglet par courtier, cible 0.14.0)

2026-12-22, même jeu fictif, version compilée, `cargo test --release mesures_etape -- --ignored --nocapture --test-threads=1`. SQLite v11.

| Mesure | Médiane | 95e centile | Plafond |
|---|---|---|---|
| `brokers_day`, trois courtiers | 7,8 ms | 8,2 ms | — |
| `connections_list`, trois connexions | 7,6 ms | 8,0 ms | 20 ms |
| `bilan_get` | 164,8 ms | 179,1 ms | — |
| Fiscalité | 19,1 ms | 19,6 ms | — |
| Synchronisation rejouée | 24,0 ms | 25,4 ms | — |

Changement d'onglet, dans un navigateur avec un cœur simulé qui répond aussitôt, 20 passages : médiane 29 ms, au plus 35 ms (plafond 300 ms). C'est le temps de l'écran seul : celui de la vraie fenêtre y ajoute les lectures ci-dessus. Il n'a pas été mesuré.

## Étape 11, lot 113 (XTB)

2026-12-22, fichier inventé de 5 000 opérations (2,2 Mo), base en mémoire, version compilée, 20 passes. `node scripts/xtb-echantillons.mjs --gros <dossier>`, puis `VIGIE_XTB_GROS=<dossier>/gros.xlsx cargo test --release mesures_xtb -- --ignored --nocapture`.

| Mesure | Médiane | 95e centile |
|---|---|---|
| Aperçu (lecture du fichier) | 105 ms | 114 ms |
| Premier import | 220 ms | 231 ms |
| Même fichier importé à nouveau | 125 ms | 131 ms |

Non mesuré : l'association des titres et la lecture des clôtures, qui dépendent du réseau.

## Étape 14, lot 145 (assurance vie)

2026-12-25, contrat inventé de 61 relevés et 12 supports, 1 807 clôtures chacun, base en mémoire, version compilée, 40 passes. `cargo test --release mesures_linxea -- --ignored --nocapture`.

| Mesure | Médiane | 95e centile |
|---|---|---|
| `insurance_view` | 4,9 ms | 5,4 ms |

Non mesuré : la recherche des cours, qui dépend du réseau.
