# Plan de construction, étape 11 : XTB, un courtier au comptant par import de fichier

Plan du 21 décembre 2026, **validé par l'utilisateur le même jour**. Point de départ : `main`, après `6e87613`, Vigie 0.12.0, SQLite v10. Il prolonge [PLAN.md](PLAN.md) à [PLAN-9.md](PLAN-9.md) ; « PLAN-10 » désigne déjà « Mes courtiers » dans le code. Le dernier lot numéroté est le 104.

Choix de l'utilisateur (21 décembre 2026) :

- XTB est lu par le **fichier Excel** que l'utilisateur exporte de xStation. L'API officielle est fermée depuis le 14 mars 2025 et l'accès non officiel est écarté.
- Le **parcours de connexion** de [maquettes/xtb.html](maquettes/xtb.html) est validé.
- La **page XTB reprend les pages de Trade Republic** : Marchés, Bilan, Fiscalité, Actualités, Projection. Pas de page propre à XTB. Rien d'un courtier n'entre dans les pages de l'autre.

| Ordre | Chantier | Résultat vérifiable | Lots |
|---|---|---|---|
| 1 | Lire un vrai export, trancher les inconnues | `docs/xtb.md`, échantillons inventés | 105 |
| 2 | Séparer les courtiers dans les pages | Deux courtiers au comptant, aucun chiffre mélangé ; Trade Republic identique | 106, 107 |
| 3 | Lire le fichier | Opérations traduites, fichier refusé en entier au moindre doute | 108 |
| 4 | Associer les titres | Chaque symbole a un ISIN vérifié | 109 |
| 5 | L'import dans Vigie | Parcours de la maquette, réimport sans doublon, retrait | 110 |
| 6 | Les cours sans Trade Republic | Valeur, gains et courbes de XTB, Trade Republic déconnecté | 111 |
| 7 | Les textes et la livraison | Écrans justes pour XTB, photographie XTB, version 0.13.0 | 112, 113 |

---

## 0. Règles pour l'exécutant

1. Reprendre les § 0 de PLAN-5 à PLAN-9 : un commit local par lot « Lot N : titre », sur `main`, suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`. Aucun envoi, tag ni publication.
2. **Dépôt public : le fichier réel de l'utilisateur n'y entre jamais**, ni son nom, ni son numéro de compte, ni une ligne recopiée. Il est lu hors du dépôt. Les échantillons sont inventés.
3. **Les chiffres de Trade Republic ne changent pas.** `cargo test photographie` reste identique à chaque lot, sans réenregistrement.
4. Aucun nom de courtier dans les écrans, sauf le formulaire `src/ui/connexions/xtb.ts`. Les écrans lisent les capacités et le nom de la connexion.
5. Aucun appel réseau à XTB.

## 1. Ce que l'étude du code a montré

| Constat | Où | Conséquence |
|---|---|---|
| Les pages additionnent **tous** les comptes au comptant, sans regarder la connexion | `commands::read_entries`, et dans `db/repo.rs` : `movements`, `held`, `history`, `charges`, `gifts`, `withheld`, `tax_operations`, `transactions_filtered` | Sans les lots 106 et 107, importer XTB fausserait les totaux de Trade Republic |
| D'autres requêtes lisent `transactions` directement | `views/frais.rs`, `views/briefing.rs` | À filtrer aussi |
| La valeur et les courbes viennent des clôtures de Trade Republic | `tr_daily_close`, `repo::closes` | XTB a besoin de ses propres clôtures (D6) |
| Cours, fiches et recherche passent par la session Trade Republic | `AppState::channel`, `sync::run`, `market_live` | XTB doit vivre sans elle (D6, D7) |
| La liste de suivi est celle du compte Trade Republic, remplacée à chaque lecture | `repo::watchlist_replace` | XTB a sa liste, gardée par Vigie (D8) |
| Les répartitions cibles sont rangées par PEA, CTO ou Crypto, sans courtier | `allocation_targets` | Migration (§ 3) |
| Des textes disent « Trade Republic » en dur | `chartView.ts`, `ficheView.ts`, `rapport.ts`, `fiscaliteWidgets.ts`, `palette.ts`, `compareMenu.ts`, `bilanView.ts` | Lot 112 |
| OpenFIGI va de l'ISIN au symbole, jamais l'inverse | `market/openfigi.rs` | Il vérifie un ISIN, il ne le trouve pas (D4) |

## 2. Décisions de conception

- **D1 — La connexion est un paramètre, pas un réglage global.** Les lectures ci-dessus prennent la connexion en argument obligatoire : le compilateur désigne chaque appelant oublié. Les commandes qui rendent des chiffres personnels la reçoivent de l'écran (`state.courtier`). L'écran jette une réponse arrivée après un changement de courtier. Un même titre détenu chez les deux donne deux positions, chacune dans son espace.
- **D2 — Ce qui reste commun.** Les données de marché d'un titre (fiche, bougies, actualités) ne sont à personne et sont partagées. Les alertes de cours sont jugées quel que soit le courtier affiché. L'icône de la zone de notification et les outils de Claude suivent le courtier choisi.
- **D3 — Le fichier est refusé en entier** si une ligne d'achat ou de vente d'action ou d'ETF n'est pas comprise. Les lignes de CFD sont laissées de côté et comptées dans l'aperçu. Un type d'opération inconnu mais sans titre est gardé en `OTHER` et signalé. Les en-têtes sont cherchés par nom, jamais par position. L'aperçu dit combien de lignes de CFD sont ignorées et leur résultat en euros. CFD et comptant se trient sur la colonne `Category`, jamais sur le symbole (`docs/xtb.md`).
- **D4 — Du symbole à l'ISIN.** Dans l'ordre : association déjà confirmée (`instrument_aliases`, courtier `XTB`), instrument déjà connu de Vigie, recherche de Trade Republic si elle est connectée. Sinon, l'utilisateur **saisit l'ISIN**. Tout ISIN est contrôlé (clé de contrôle, puis OpenFIGI : le symbole et la place doivent correspondre). Un ISIN valide sous un autre symbole, ou inconnu d'OpenFIGI, demande une confirmation à part. Plusieurs réponses possibles : l'utilisateur choisit. Jamais de choix silencieux. Le vrai export en contient plusieurs dizaines : les titres sont montrés dans **un seul tableau prérempli**, positions ouvertes d'abord, avec une seule confirmation. La saisie à la main reste l'exception.
- **D5 — Réimport sans doublon.** L'identifiant d'une opération est `xtb:<compte>:<identifiant du fichier>`. Une opération connue n'est pas réécrite ; si son contenu diffère, l'aperçu le dit et rien n'est importé. Un fichier plus court n'efface rien. Les frais et taxes que XTB débite après coup restent des lignes à part, jamais fondues dans l'achat ou la vente.
- **D6 — Clôtures et cours.** Les clôtures des connexions sans cours en direct viennent de Yahoo et vont dans une table à part, en euros. `tr_daily_close` n'est jamais écrit par XTB. On préfère une place cotée en euros, sauf pour une action américaine de XTB (`.US`), lue sur sa bourse américaine : ses places en euros échangent peu et restent parfois sans cours du jour ; sinon, conversion au taux de la BCE du jour. Le cours du jour est relu toutes les 5 minutes, fenêtre visible. Sans cours, Vigie affiche « — », jamais 0 €.
- **D7 — Ce que Trade Republic apporte aux fiches** (analystes, composition des ETF, actualités) s'affiche s'il est connecté ou déjà lu. Sinon, la section dit calmement ce qui manque. XTB n'oblige jamais à avoir Trade Republic.
- **D8 — « Suivis ».** XTB a l'onglet, comme Trade Republic, avec une liste locale. Vigie n'écrit rien chez XTB. Les onglets PEA, CTO et Crypto ne montrent que les comptes qui existent.
- **D9 — Fraîcheur.** Le bandeau de la maquette est le seul ajout aux pages : date de fin du fichier et « Importer la suite ». Il passe en orange après 30 jours. Il apparaît pour toute connexion `FILE_IMPORT`. Le menu des courtiers dit « Au 19 déc. ».
- **D10 — Retirer XTB.** Il n'y a pas d'identifiants à oublier. L'action devient « Retirer XTB » : après confirmation, Vigie efface les comptes et opérations importés de XTB, et rien d'autre. Un nouvel import les ramène. Le fichier de l'utilisateur n'est jamais touché ni copié.
- **D11 — Plusieurs comptes.** Un fichier est un compte. Un numéro de compte jamais vu demande CTO ou PEA, puis rejoint la même connexion XTB. Les comptes qui ne sont pas en euros sont refusés à cette étape.
- **D12 — Fiscalité.** La page calcule XTB seul et le dit, car une déclaration réunit tous les courtiers. Une retenue absente du fichier est « inconnue », pas 0 €.

## 3. Base de données : migration v11

La migration tient dans une transaction, comme les précédentes : si elle échoue, la base reste en v10. Une base v11 ne s'ouvre plus avec la 0.12.0.

| Changement | Contenu |
|---|---|
| Nouvelle `market_daily_close` | `isin`, `day`, `close` en euros, `source` ; clé `isin` et `day` |
| Nouvelle `file_imports` | connexion, compte, début et fin de période, date d'import, empreinte du fichier, nombre d'opérations ajoutées. Pas le nom du fichier |
| Nouvelle `local_watchlist` | connexion, `isin`, position |
| `allocation_targets` reconstruite avec `connection_id` | les lignes existantes reçoivent `tr` ; aucune table ne pointe vers elle |

`accounts`, `transactions` et `broker_positions` ne changent pas : elles ont déjà `connection_id`.

## 4. Les lots

**Lot 105 — Lire un vrai export.** *Fait : `docs/xtb.md`, aucune condition d'arrêt.* Demande le fichier de l'utilisateur. Relever dans `docs/xtb.md` les feuilles, colonnes, types, formats de date et fuseau, ventes en deux lignes, fractions d'actions, dividendes, retenues, frais de change, devise des montants, et présence des positions ouvertes. Vérifier le chemin exact dans xStation. Fabriquer les échantillons. **Arrêt si les montants en euros ou un identifiant stable d'opération manquent** : revenir vers l'utilisateur.

**Lot 106 — Séparer les lectures.** Migration v11. Connexion obligatoire dans `repo.rs`, `read_entries`, `frais.rs`, `briefing.rs`. Test de cloisonnement (§ 5).

**Lot 107 — Séparer les commandes et les écrans.** Portefeuille, courbe du jour, Bilan, Fiscalité, Projection, Répartition, Frais, Briefing, Actualités, Fiche, liste de suivi, Claude. Relever ce que Claude garde par jour (le brief) et le séparer. Changer de courtier relit la page affichée.

**Lot 108 — Lire le fichier.** *Fait.* `src-tauri/src/xtb/` : lecture des feuilles avec `calamine`, puis traduction vers `BrokerOperation` et `BrokerPosition`. Fonctions pures, taille du fichier limitée. Ligne `XTB` du catalogue : `FILE_IMPORT`, `CASH`.

**Lot 109 — Associer les titres.** *Fait.* D4, et la création de la fiche minimale d'un titre que Vigie ne connaît pas.

**Lot 110 — L'import dans Vigie.** *Fait.* Commandes `import_preview` (n'écrit rien) et `import_commit` (une transaction). Formulaire `xtb.ts`, « Importer la suite », bandeau, retrait. Les quantités calculées sont comparées aux positions du fichier s'il les contient ; un écart est montré avant l'ajout.

**Lot 111 — Les cours.** *Fait.* D6 : une boucle de marché qui ne dépend pas de la session Trade Republic (`sync/quotes.rs`). La place est choisie en euros d'abord, puis contrôlée avec les prix payés. Les clôtures d'avant une division d'actions sont rendues telles qu'elles étaient cotées. Les taux viennent des fichiers publiés par la BCE (`eurofxref-hist`), l'autre service répondant en 20 à 35 secondes. Un titre sans aucun cours affiche « — » ; dans les totaux, il compte au dernier prix payé, et Vigie dit combien de titres sont dans ce cas.

**Lot 112 — Les textes.** *Fait.* Remplacer les noms en dur par le nom de la connexion et la vraie source des prix. Passer chaque page avec XTB seul, puis avec les deux courtiers. Au passage : les versements passés et la date d'ouverture du PEA sont gardés par courtier.

**Lot 113 — Livraison.** Photographie XTB ajoutée à côté des autres, captures dans `docs/captures/etape11/`, mesures, `connecteurs.md`, `NOUVEAUTES.md`, version 0.13.0. L'essai avec le vrai fichier et la décision de publier reviennent à l'utilisateur.

## 5. Vérifications

À chaque lot : `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` complet, photographies existantes identiques.

- **Cloisonnement** : la base figée, avec un XTB inventé en plus qui détient un titre commun, donne pour Trade Republic exactement la photographie d'aujourd'hui, sur toutes les pages.
- **Fichier** : chaque échantillon, un PDF, un Excel étranger, une colonne absente, une ligne illisible, un fichier vide ou tronqué. Un refus n'écrit rien.
- **Réimport** : deux fois le même fichier, périodes qui se chevauchent, fichier plus ancien.
- **ISIN** : clé fausse, symbole d'une autre place, deux candidats.
- **Cours** : place en dollars, jour férié, Yahoo en panne, Trade Republic déconnecté.
- **Retrait** : XTB disparaît ; comptes, secrets et chiffres de Trade Republic et d'IG intacts.
- **Migration v11** : v10 vers v11 sans perte, échec en route sans effet, base v12 refusée.

## 6. Hors de cette étape

CFD de XTB, comptes en devises, lecture automatique d'un dossier de téléchargement, relevés PDF, total réunissant plusieurs courtiers.

## 7. Ce qu'il faut de l'utilisateur

Pour le lot 105 : un export Excel couvrant tout l'historique, avec si possible un achat, une vente et un dividende, posé **hors du dépôt**. Les lots 106 et 107 n'en dépendent pas et peuvent commencer avant.
