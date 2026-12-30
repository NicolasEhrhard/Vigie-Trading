# À valider au retour de l'utilisateur

Un point par ligne. Une section par lot.

## Résumé pour le retour

### 0.10.1 (étape 7, fondations multi-courtiers)

Lots 81 à 88 faits, sans rien de visible : Vigie 0.10.1 doit montrer exactement ce que montrait la 0.10.0. 421 tests Rust passent (6 ignorés, dont les mesures), `cargo fmt --check` et `cargo clippy --all-targets -- -D warnings` sont propres, `npx tsc --noEmit`, `npm run build` et `scripts/simulation.test.mjs` passent, l'installeur est construit. La photographie des écrans (lot 81), enregistrée sur la 0.10.0, est **identique** sur la 0.10.1 : elle n'a jamais été réenregistrée.

À faire par toi, en premier :
1. **Essayer sur une copie de ta base**, avec `VIGIE_DATA_DIR`, comme pour la 0.10.0 : le Bilan, la fiscalité, la fiche d'un titre, le Miroir doivent donner les mêmes chiffres qu'avant. La base passe à la version 9 à la première ouverture ; une 0.10.0 ne pourra plus l'ouvrir (elle est dans les nouveautés).
2. **Décider de la publication** : rien n'a été envoyé, étiqueté ni publié.

Ce qui est prêt pour l'étape suivante (l'écran Connexions et le démarrage sans Trade Republic) :
- un contrat de connecteur (`broker/`) et un catalogue ; Trade Republic en est le seul membre, et un courtier fictif de test prouve qu'un autre s'ajoute sans toucher aux calculs ni aux écrans (six étapes dans `docs/connecteurs.md`) ;
- une table `connections` (une ligne, `tr`), des comptes rangés par connexion et par famille, des opérations qui portent leur `flow`, des alias d'instrument (`instrument_aliases`), des sources d'erreur sans liste en base ;
- `sync/` découpé en `broker` et `market`, un registre `Connections` ; la commande `connections_list()` existe mais l'écran ne l'appelle pas ;
- une liste autorisée des appels à Trade Republic, vérifiée par test.

Points ouverts :
1. Le plan prévoyait un `Connector` qui porte la session et `REFERENCES connections(id)` sur les colonnes `connection_id` : le premier n'est pas fait (un second type `Access` porte les liens), le second est refusé par SQLite (lots 82 et 84, `blocages.md`).
2. La liste de suivi (`watchlist`) reste lue dans `sync/market.rs` avec les topics de Trade Republic : elle n'est pas dans le contrat (lot 85).
3. Une transaction par lecture et non par connexion (lot 85).
4. Cinq appels de `tr/topics.rs` n'ont aucun appelant : ils sont sur la liste autorisée, à supprimer ou non (lot 87).
5. Rien n'a été lancé dans la vraie application ni sur la vraie base ; la mise à niveau 0.10.0 → 0.10.1 est vérifiée sur la base figée en v8 (lot 81) et sur le jeu de PLAN-5 § 7.2 (copie en v8, migrée en 42 à 45 ms).
6. La requête des mouvements et celle de l'estimation fiscale filtrent les comptes par sous-requête et non par jointure : la jointure ajoutait 15 % au temps de la fiscalité, au-delà des 10 % tolérés (lot 88, `mesures.md`).

### 0.10.0 (étape 6)

Lots 71 à 78 et 80 faits, lot 79 (Claude explique une projection) reporté comme le plan le permet. Les tests Rust passent, ainsi que les bancs d'essai `scripts/etape6.html` et `scripts/simulation.html` (navigateur, Tauri simulé, données fictives).

À voir dans la vraie fenêtre, avec le compte réel, en premier :
1. Bilan › Ce que ça coûte › « Ce que tes frais coûteront » : les frais courants donnés par Trade Republic pour chaque ETF, et le tiroir des équivalents d'un ETF MSCI World ou S&P 500.
2. Onglet Projection (refait après essai) : versements, retraits, moyenne reprise du passé, phrase « à partir de … les gains couvrent tes retraits ».
3. Bilan › Répartition › Ma cible, puis un simulateur sur une ligne crypto : ligne « Écart à ta cible ».

Points ouverts :
1. Catalogue d'ETF relevé sur justETF le 15/12/2026, pas sur les DIC des émetteurs : contrôler les frais courants avant publication (`docs/sources-etape6.md`).
2. Essayé par l'utilisateur le 15/12/2026 en version de développement, sur une copie de la base (`VIGIE_DATA_DIR`) et avec le compte réel : frais et répartition validés, Projection refaite puis validée.
3. La projection porte sur les comptes Trade Republic seulement ; « PEA + CTO » est le seul périmètre combiné proposé. Les tables d'objectifs créées par le premier essai restent dans la copie de test (`vigie-essai-0.10`), sans effet.
4. Les mesures du § 7.2 de PLAN-6 n'ont pas été relevées en version compilée.

### 0.4.0 (étape 4)

Les lots 30 à 45 sont faits. Les 301 tests passent (4 ignorés) ; installeur construit.
À faire après la publication : vérifier que la 0.4.0 s'installe par la mise à jour automatique et que le portefeuille, les alertes existantes et les réglages sont intacts (fin du lot 46).
À voir dans la vraie fenêtre, en premier : le Miroir et « Pour ta déclaration » avec le compte réel, puis « Exporter en PDF » de la Fiscalité (voir les sections « Lot 44 » et « Lot 45 »).

### Étape 2

L'étape 2 (version 0.2.0) ajoute la vue Bilan, la fiche d'un titre, Claude (analyse, brief du jour, questions) et la vue Fiscalité avec export CSV.
La version 0.2.1 permet d'utiliser Claude avec un abonnement Pro ou Max, par Claude Code, sans clé API (voir `claude-code.md`).
Installeur construit : `app\src-tauri\target\release\bundle\nsis\Vigie_0.2.1_x64-setup.exe`.
Les tests passent sans réseau ; les écrans de la 0.2.1 n'ont été vus que dans un navigateur avec de fausses données.

À tester en premier : installer Claude Code, se connecter avec `claude auth login`, puis dans Vigie « Réglages de Claude », « Tester la connexion », une analyse, le brief et les questions du panneau.

Points ouverts, du plus important au moins important :
1. Aucun appel réel à Claude n'a été fait, ni avec une clé ni avec un abonnement (voir « Claude avec l'abonnement » en fin de document).
2. Fiscalité : confirmer les taux (12,8 % ; 17,2 % puis 18,6 %), comparer avec l'IFU ; les intérêts sont calculés autrement que dans le plan (lot 20).
3. Chiffres à vérifier à la main : Bilan face à Trade Republic, historique et prix de revient d'un titre.
4. Vitesse et mémoire à mesurer dans l'application, surtout l'ouverture d'une fiche (jusqu'à 1,85 Mo envoyés à l'écran).
5. Actualités : Trade Republic a répondu une liste vide, leur forme reste inconnue (lot 15 à compléter).
6. Deux applications 0.1.0 sont installées (« Mon suivi » et « Vigie ») : désinstalle « Mon suivi » sans supprimer les données.

## Lot 12

À regarder :
- Au premier lancement, la base existante passe en version 2 (aucune perte attendue). Vérifier que les titres, les opérations et les gains sont toujours là.
- Les trois onglets « Marchés », « Bilan », « Fiscalité » basculent bien entre les vues ; `Ctrl 1`, `Ctrl 2`, `Ctrl 3` aussi.
- Le bouton « Fiche I » (en-tête du graphique) et la touche `I` ouvrent la vue « Fiche » (vide à ce stade) ; `Échap` revient à la vue d'où l'on vient.
- Le plein écran `F` ne marche qu'en Marchés ; la vue choisie est retrouvée au redémarrage.
- La mise en page de la barre du haut (onglets, recherche, bouton « Demander à Claude ») : vue seulement dans un navigateur avec de fausses données (voir lot 14), pas dans la vraie fenêtre.

Décisions prises seul :
- La barre garde le nom « Vigie » (le plan écrit « Mon suivi », mais le logo et le nom ont changé depuis, au commit « New logo Vigie »).
- Le bouton « Demander à Claude » est affiché mais ne fait rien avant le lot 17.
- Les onglets sont des `<button>` (pas des liens `<a>` comme dans la maquette) ; la règle CSS `.vues` est adaptée en conséquence.
- Dans `etape2.css`, les noms de classes déjà pris par `app.css` sont renommés pour éviter les conflits : Bilan `#courbe` devient `#bilanCourbe` et `.tri` devient `.rendement` ; Fiche `.centre`, `.entete`, `.prix`, `.outils`, `.perf`, `.droite`, `.tri` deviennent `.fiche-<nom>`.
- Les trois vues montrent un simple titre (`h1.titre-vue`) en attendant leur contenu.

## Lot 13

À regarder :
- Après la première synchronisation, la table `instrument_tags` se remplit (les fiches de tous les titres sont relues une fois, car la migration remet leur date de lecture à 1). Non vérifié : il faut une connexion à Trade Republic.
- `bilan_get` et `benchmark_curve` sont testés sans réseau (base en mémoire pour le Bilan, valeurs chiffrées du plan pour les calculs). Les appels réels, y compris la récupération des trois indices sur Yahoo, restent à voir avec la vue Bilan (lot 14).

Écarts et décisions prises seul :
- Contrôle de la devise d'un indice : la devise lue par `repo::source_currency` n'est jamais enregistrée pour un symbole d'indice (la table `chart_sources` n'a pas de ligne pour lui). Le contrôle « pas coté en euros » est donc écrit comme demandé, mais ne peut se déclencher que si une devise est connue. EUNL.DE, SXR8.DE et ^FCHI sont cotés en euros.
- Indice de comparaison : une opération plus ancienne que l'historique de l'indice utilise sa toute première clôture (le plan ne dit rien de ce cas).
- Gain de chaque jour : aujourd'hui compte comme une case s'il a une clôture ou si c'est un jour de semaine. Un jour (ou un mois) où quelque chose était détenu, sans aucune clôture connue avant lui, n'a pas de case (ou un gain de 0 pour un mois), car la valeur de départ est inconnue.
- Les clôtures Trade Republic ne couvrent qu'environ 13 mois : les années plus anciennes de la liste peuvent donc avoir un calendrier vide.
- `Entry`, ses champs et ses méthodes `price`, `value`, `cost` passent en `pub(crate)` (nécessaire pour les utiliser depuis `views/bilan.rs`), en plus de `read_entries`.

## Lot 14

À regarder, en lançant l'application avec les vraies données (rien n'a pu être vu avec Trade Republic) :
- La vue Bilan à côté de `maquettes/etape2/bilan.html` : valeur, courbe (valeur, argent investi en escalier, indice en pointillés), bande de 7 cases, calendrier des gains par jour, barres par mois, répartition, table des positions.
- Le périmètre (Tous, PEA, CTO, Crypto), la durée (1M à Tout), « Comparer avec », l'année et l'axe de répartition : chaque choix est enregistré (`ui.bilanScope`, `ui.bilanRange`, `ui.bilanBenchmark`, `ui.bilanAxis`) et retrouvé au redémarrage.
- Un clic sur une ligne de la table ouvre la fiche (vide pour l'instant).
- Les valeurs : comparer la valeur, le gain du jour et le rendement annuel moyen avec ceux du panneau « Mes gains » et de Trade Republic.
- La carte « Ta journée expliquée » n'existe pas encore : son emplacement, à droite de la courbe, est vide (lot 18).

Vérifié sans Trade Republic : la vue a été affichée dans un navigateur avec de fausses données (disposition, interactions, raccourcis `Ctrl 1/2/3`, ouverture de la fiche et retour par `Échap`). Aucun défaut visible.

Décisions prises seul :
- Les identifiants HTML de la vue commencent par `bilan` (`bilanCourbe`, `bilanCompte`, `bilanPositions`, ...), car `courbe`, `compte` et `positions` existent déjà dans le poste de travail.
- Le calendrier laisse une case vide pour un jour sans cote (jour férié) afin de garder les lignes alignées sur les jours de la semaine ; il passe à 7 lignes s'il y a des cases de week-end (crypto).
- Après un échec de l'indice (réseau), il n'est redemandé qu'au prochain changement, ouverture de la vue ou synchronisation, pas à chaque cours reçu.
- La ligne d'un titre vendu reste cliquable (la maquette ne la rendait pas cliquable) pour ouvrir sa fiche.
- Si l'année en cours n'a aucune opération, la vue montre la dernière année qui en a une.

## Lot 15

À regarder :
- `docs/tr-correspondances-2.md` : relevé fait en ton absence, donc seulement « provisoirement validé ». À relire, surtout la section « Actualités » (voir plus bas) et le choix du rendement du dividende.
- Les 7 échantillons `docs/tr-samples/` (`stockDetails-fr|us|etf|crypto`, `neonNews-fr|us`, `instrument-etf`) : vérifier qu'ils ne contiennent rien de personnel.

Résultat du relevé (une seule tentative, commande `cargo run --bin tr_discovery -- etape2`) : réussi. La session enregistrée a fonctionné sans confirmation sur le téléphone ; les 7 demandes ont reçu une réponse sans erreur.

Constats :
- `neonNews` répond `[]` (liste vide) pour TotalEnergies et pour Tesla. La forme d'une actualité n'a pas pu être relevée : seuls `createdAt` et `headline` sont connus, d'après `ref/pytr`. Le lot 16 lit ces deux champs (et rien d'autre : pas de source, pas de lien) ; une actualité sans lien s'affiche sans clic. À refaire quand l'utilisateur sera là, par exemple sur un autre titre ; aucune nouvelle tentative n'a été faite, comme demandé.
- `stockDetails` est accepté mais vide pour un ETF et pour une crypto : leurs « Chiffres clés » viennent de la fiche `instrument` (`fundInfo`) pour l'ETF, et il n'y en a pas pour la crypto.
- Le rendement du dividende n'existe pas dans `company` (`dividendYieldSnapshot` vaut `null`) : je prends le rendement de la dernière année complète de `aggregatedDividends`.
- « Siège » et « Nombre de lignes » (fonds) n'existent pas : ils ne seront pas affichés.
- Les titres échantillonnés ont été pris dans la base locale (sans demande Trade Republic) : une action française, une action américaine, un ETC adossé à un métal (« ETF ») et une crypto-monnaie. Aucun ETF ordinaire n'a donc été relevé.

Écarts et décisions prises seul :
- L'application Vigie était ouverte pendant le relevé (le programme de relevé recommande de la fermer, car les deux actualisent la même session). Je ne l'ai pas fermée. Si, au retour, l'application demande de se reconnecter, c'est probablement la cause.
- `tr_discovery` : liens contenant `apikey=` masqués en plus (la fiche d'un fonds contient des liens de documents avec une clé d'accès de fundinfo) ; le masquage a été appliqué à la main à `instrument-etf.json`, car aucune seconde demande n'était permise.
- `tr/models.rs` : le test de lecture des échantillons connaît les nouveaux fichiers (29 au lieu de 22) ; les modèles viennent au lot 16.

## Lot 16

À regarder, en lançant l'application avec les vraies données (rien n'a pu être vu avec Trade Republic) :
- La fiche d'une action du PEA, d'une action américaine, d'un ETF et d'une crypto, à côté de `maquettes/etape2/fiche.html` en état « Jamais lancée ». Le bandeau d'analyse est dans cet état, bouton « Lancer l'analyse » grisé ; contexte, figure, Fibonacci, scénarios et phrases de lecture montrent leur texte d'attente.
- Le menu de gauche suit la section visible ; les trois graphiques du momentum défilent ensemble ; la saisonnalité s'affiche (ou « Historique trop court… ») ; un clic sur une actualité ouvre le navigateur (non vérifié : voir plus bas).
- Mon historique et le prix de revient après chaque opération : à vérifier à la main sur un titre avec toi (le calcul utilise `positions.rs`, par compte).
- La molette de la souris défile la page au-dessus des graphiques de la fiche (elle ne zoome pas) ; les durées 1M à Max changent la zone du grand graphique.

Vérifié sans Trade Republic : la fiche a été affichée dans un navigateur avec de fausses données, calculées par le vrai code Rust (indicateurs, performances, unités de temps, saisonnalité sur 12 ans de cours inventés) et les vrais échantillons de `docs/tr-samples` pour le reste. Disposition, graphiques, infobulles, bascule Montagne / Bougies, durées, cases MM50 et MM200, suivi du menu, mise à jour par `prices` et `sheet-updated`, fiche d'ETF et section Actualités cachée : aucun défaut visible. Les 4 titres réels, la fenêtre Tauri et l'ouverture du navigateur n'ont pas été vus.

Constats sur les données :
- `neonNews` répond une liste vide : la forme d'une actualité reste inconnue. Correction de la note du lot 15 : `tr/models.rs` lit `createdAt` et `headline` (connus par pytr) et, en plus, deux champs optionnels dont les noms sont des suppositions : `source` (ou `provider`) et `url` (ou `link`). Sans eux, l'actualité s'affiche sans source ni lien. À vérifier dès qu'une vraie actualité est reçue ; sans cela, « un clic ouvre le navigateur » ne peut pas marcher.
- Un lien n'est ouvert que s'il commence par `https://` (commande `open_link`).

Écarts et décisions prises seul :
- Rendement du dividende : celui de la dernière année complète de `aggregatedDividends` (le champ prévu est toujours vide). « Siège » et « Nombre de lignes » n'existent pas : non affichés.
- Description de la société : affichée en paragraphe au-dessus des trois colonnes de « La société », plutôt que comme ligne de « Chiffres clés ».
- « Encours du fonds » = `marketCap.value` de la fiche du titre : Trade Republic ne dit pas si c'est l'encours du fonds ou la capitalisation de la ligne.
- Ordre des cartes de performance : celui de la maquette (« Depuis le 1er janvier » en cinquième), le plan ne donne que la liste.
- Saisonnalité : une année n'est retenue que si les cours couvrent aussi la fin de la fenêtre (écart de 7 jours au plus, comme pour le début) ; s'il y a moins de 10 années, « 10 dernières années » prend toutes celles qui existent et affiche « (n sur N) ».
- Unités de temps : « MACD » peut être « — » (et ne compte pas dans le score) quand il n'y a pas assez de bougies ; une unité sans aucune bougie donne « Neutre ». Les lignes 4 heures et 1 heure sont complétées en tâche de fond à la première ouverture (les bougies à l'heure peuvent mettre un moment), puis la fiche se recharge toute seule.
- Courbe en autre devise (action américaine cotée en dollars sur Yahoo) : le prix de revient n'est tracé que si le graphique est en euros (comme au poste de travail) ; sinon la ligne « cours » du graphique des niveaux et des « Niveaux clés » est la dernière clôture du graphique, pas le prix en euros de Trade Republic.
- Le coût estimé du bandeau pour Claude Sonnet 5.5 (0,05 à 0,15 $) est une moitié de celui d'Opus : le plan ne donne pas de chiffre.
- `Cargo.toml` : `tauri-plugin-opener` ajouté, `Cargo.lock` mis à jour.
- `AppState` : un ensemble `sheet_refreshing` évite de redemander deux fois la même fiche en même temps.

Tests ajoutés (tous passent) : stochastique et ATR (valeurs du plan), performances (1 an, 3 ans, 5 ans, 1 semaine, début d'année), lecture des unités de temps (5, 2, 0, −2, −4), regroupement en 4 heures, saisonnalité (8 ans, 3 ans, fenêtre à cheval sur deux années, centiles, moyennes par mois), lecture de chaque nouvel échantillon de `tr-samples`, liste d'actualités, chiffres clés, fonds, avis des analystes, agenda, historique et prix de revient après chaque opération, lecture de la base (documents, étiquettes, historique), adresses `https://`.

## Lot 17

Il n'y a pas de clé API Anthropic en ton absence : aucun appel réel n'a été fait. Les critères « Terminé quand » qui demandent un appel réel sont remplacés par « le code existe et ses tests sans réseau passent » (plan § 0 bis, point 4).

À faire au retour (essais réels, une clé de ton choix, saisie par toi dans « Réglages de Claude ») :
- Cliquer sur « Tester la connexion » : doit afficher « Connexion réussie. ».
- Fermer et relancer l'application : la clé doit toujours être là, avec « …<4 derniers caractères> ».
- Saisir une fausse clé (qui commence par le préfixe attendu) puis tester : doit afficher « Clé API refusée. Vérifie-la dans les réglages de Claude. », et une ligne « Claude » doit apparaître dans le panneau des erreurs de l'indicateur d'état.
- Vérifier que « Supprimer la clé » (deux clics) l'efface, et que la déconnexion de Trade Republic ne l'efface pas.
- Les essais réels des lots suivants (à faire aussi) : analyse d'un titre détenu, analyse d'un titre non détenu, brief du jour, et les quatre suggestions du panneau « Demander à Claude » plus deux questions libres.

Vérifié sans clé :
- Les tests sans réseau passent : corps de la demande (ni `temperature`, ni `top_p`, ni `top_k`, ni `thinking`, ni `stream`), outil de recherche web présent seulement si activé, lecture du texte et des sources, coût, messages des codes 401, 403, 429, 500, 529 et 400, suites `pause_turn` (4 au plus), échec enregistré sans la clé dans `app_errors`, refus du modèle, serveur injoignable, écriture dans `ai_usage`.
- Ces tests parlent à un petit serveur local écrit dans les tests (adresse 127.0.0.1), jamais à Anthropic. Le client accepte donc une adresse en paramètre, uniquement pour les tests ; l'application utilise toujours l'adresse du plan.
- `rg -i "sk-ant-" app/src app/src-tauri/src` ne trouve que le préfixe de contrôle de `ai_set_key` (`secrets.rs`).
- La fenêtre « Réglages de Claude » et le panneau ont été affichés dans un navigateur avec un faux cœur (enregistrement d'une clé factice, test de connexion simulé, Échap). Rien n'a été vu dans la vraie fenêtre.

Décisions prises seul :
- Le test de connexion et le panneau n'exigent pas le consentement : le test n'envoie que « Réponds seulement : OK », rien de ton portefeuille. Les analyses, le brief et l'assistant l'exigeront (`AI_NO_CONSENT`).
- Le test de connexion n'envoie pas de bloc `system` (le plan ne lui en donne pas) et compte comme réussi dès que l'API répond sans erreur, même si la réponse est coupée par la limite de 16 jetons.
- Une demande à Claude = une ligne de `ai_usage` (les appels d'une même demande, y compris les suites `pause_turn`, sont additionnés). « Dépenses estimées » compte donc des demandes, pas des appels HTTP.
- `ai_set_key` refuse aussi une clé qui contient un espace ou un caractère de contrôle (message « Cette clé n'est pas une clé API Anthropic. »). La clé n'est pas vérifiée auprès d'Anthropic à l'enregistrement.
- « Supprimer la clé » demande une seconde confirmation par un deuxième clic (4 secondes), sans boîte de dialogue du navigateur.
- Un échec de lecture de la réponse (corps non JSON avec un code 200) affiche « Claude a envoyé une réponse que l'application ne comprend pas. » : le plan n'avait pas prévu ce cas.
- Les messages d'erreur masquent toute chaîne qui commence par le préfixe d'une clé, au cas où l'API la répéterait.
- Escape ferme d'abord la fenêtre de Claude (consentement, puis réglages), puis le panneau, avant le comportement habituel.
- Le bouton « Demander à Claude » ouvre le panneau avec « Réglages », « Nouvelle conversation » (sans effet pour l'instant) et « ✕ ». Le raccourci `Ctrl J` et le reste du panneau viennent au lot 19.

## Lot 18

Aucun appel réel à Claude n'a été fait (pas de clé). Le code existe, ses tests sans réseau passent, et l'écran a été vu dans un navigateur avec un faux cœur.

À faire au retour (essais réels, avec ta clé) :
- Lancer l'analyse d'une action détenue, puis d'un titre non détenu (le bloc « Ma position » doit dire « Tu ne détiens pas ce titre. »), puis « Expliquer ma journée » dans le Bilan. Les montrer à côté de `maquettes/etape2/fiche.html` et `bilan.html` en état « Prête ».
- Vérifier avec toi que les textes ne contiennent aucune recommandation d'achat, de vente, de renfort ou d'allègement. Une remarque sur le contenu ne se corrige pas en changeant les consignes : la noter dans `remarques-lot18.md` (non créé en ton absence).
- Vérifier que la figure et le mouvement de Fibonacci tombent sur des sommets et des creux du graphique, et que les chiffres cités dans les phrases de lecture sont ceux que la fiche affiche (sur une analyse).
- Vérifier que les sources sont cliquables (elles ouvrent le navigateur), que le coût affiché est cohérent avec la facture Anthropic, que « Analyses précédentes » retrouve les anciennes analyses, et que changer de vue pendant une analyse puis revenir montre « Claude analyse… » puis le résultat.
- Vérifier le premier usage : la fenêtre « Avant d'utiliser Claude » apparaît avant le premier envoi (analyse, brief ou question).

Vérifié sans clé :
- Tests Rust : les trois consignes sont identiques, mot pour mot, au bloc de `PLAN-2.md` (le test lit le plan) ; la définition de `publier_analyse` (`strict`, `additionalProperties: false`, tout dans `required`, seulement des types et des énumérations) ; relance unique quand la réponse n'appelle pas l'outil, puis échec « Claude n'a pas publié d'analyse. Réessaie. » ; vérification de l'analyse (niveau à 3 fois le cours écarté, point d'un samedi ramené au vendredi, point à plus de 1 ATR écarté, source `http://` écartée, Fibonacci avec deux prix égaux écarté, textes tronqués) ; le JSON envoyé pour un titre détenu et celui du brief ne contiennent aucune valeur de `accounts.id` ; une analyse et un brief complets avec un faux serveur local (corps de la demande, effort, outils, enregistrement, coût et jetons relus).
- Écran (navigateur, faux cœur) : les cinq états du bandeau et de la carte du brief, le basculement vers une autre vue pendant l'analyse puis le retour, la fenêtre de consentement, les niveaux, la figure, Fibonacci, les scénarios, les niveaux clés, l'avertissement. Un texte de Claude contenant du HTML s'affiche comme du texte.

Écarts et décisions prises seul :
- `ai_analyses` n'a pas de colonne pour les jetons ni le coût. Je les relis dans `ai_usage` : l'analyse et la ligne d'usage de sa demande sont écrites dans la même transaction avec la même heure (décalée d'une seconde si une autre demande du même type a déjà cette heure). Pas de changement du schéma du plan.
- Les contenus de Claude restent affichés sur toute la fiche dès qu'une analyse existe, même quand le bandeau montre « En cours » (relance) ou l'échec d'une relance. Le plan ne les affichait que dans l'état « Prête ». Après un échec de relance, le bandeau « Prête » garde l'analyse et ajoute « La dernière tentative a échoué : … » ; l'état « Erreur » complet ne s'affiche que sans analyse.
- Si le mouvement de Fibonacci publié est écarté (bornes inutilisables ou égales), la section affiche « Pas de mouvement de Fibonacci exploitable en ce moment. » (texte inventé, le plan n'en donne pas).
- Sans ATR (moins de 15 séances), la tolérance des points de la figure est de 2 % du dernier cours.
- Avant une analyse, le cœur redemande les bougies journalières et à l'heure du titre (comme à l'ouverture de la fiche), puis lit le cache. Un titre sans aucune bougie en cache n'est pas envoyé : « Il n'y a pas de cours de bourse pour ce titre : l'analyse n'est pas possible. ».
- `cours.actuel` et la variation du jour viennent du cours Trade Republic en direct, sinon de la dernière clôture Trade Republic ; ils sont absents s'il n'y en a aucun.
- Un brief sans position détenue n'est pas demandé : « Tu ne détiens aucune position à expliquer. ».
- Une réponse du brief sans aucun texte donne « Claude n'a pas écrit de texte. Réessaie. ».
- L'outil n'est pas imposé (`tool_choice` n'est pas envoyé, la réflexion adaptative ne l'accepte pas) ; la description de l'outil reprend une phrase par champ.
- Les « Sources » du bandeau et de la carte du brief ne sont cliquables que si leur adresse commence par `https://` (les autres s'affichent sans lien).
- Le coût de l'analyse d'un titre ou du brief (« ≈ x $ ») vient des tarifs du plan ; il s'affiche « coût inconnu » si un autre modèle (modèle de secours) a répondu.

## Lot 19

Aucun appel réel à Claude n'a été fait (pas de clé). Le code existe, ses tests sans réseau passent, et le panneau a été vu dans un navigateur avec un faux cœur.

À faire au retour : poser les quatre suggestions du panneau, puis deux questions de ton choix ; noter tes remarques dans `remarques-lot19.md` (non créé en ton absence ; une remarque sur le contenu des réponses ne se corrige pas en changeant les consignes). Regarder en particulier :
- les étapes qui s'affichent (« A consulté : … », « A cherché sur le web : … ») et que les chiffres des réponses sont ceux de l'application ;
- « Nouvelle conversation » : le fil se vide et Claude ne se souvient plus de la question d'avant ;
- une question sans clé affiche « Pour utiliser Claude, ajoute ta clé API Anthropic. » avec le bouton « Ajouter une clé API » ; sans accord, rien n'est envoyé ;
- `Ctrl J` ouvre et ferme le panneau dans les trois vues et dans la fiche ; Entrée envoie, Maj Entrée passe à la ligne ;
- le coût affiché sous chaque réponse et le total « Dépenses estimées ce mois-ci » des réglages.

Liste complète des essais réels à faire au retour (lots 17 à 19, tous reportés faute de clé) :
- Réglages : saisie de la clé, « Tester la connexion » (« Connexion réussie. »), clé fausse (message du plan et ligne « Claude » dans les erreurs), la clé est toujours là après redémarrage, « Supprimer la clé », la déconnexion de Trade Republic ne l'efface pas.
- Analyse d'un titre détenu, avec recherche web (contexte, sources cliquables, niveaux, figure, Fibonacci, scénarios, phrases de lecture).
- Analyse d'un titre non détenu (« Tu ne détiens pas ce titre. »).
- Analyse avec la recherche web désactivée (un seul thème de contexte disant que le contexte n'a pas pu être vérifié), et avec Claude Sonnet 5.5.
- « Relancer l'analyse », « Analyses précédentes », changer de vue pendant l'analyse puis revenir.
- Brief du jour (« Expliquer ma journée », « Refaire »).
- Les quatre suggestions et deux questions libres de l'assistant, dont une qui demande une recherche web et une qui porte sur un titre précis.

Vérifié sans clé :
- Tests Rust : définitions des quatre outils (`strict`, `additionalProperties: false`, tout dans `required`), `get_transactions` avec `kind` = `DIVIDEND` ne renvoie que des dividendes, aucun résultat d'outil ne contient la valeur de `accounts.id`, bornes de dates, types inconnus, boucle de l'assistant avec un faux serveur local (plusieurs appels d'outils dans un seul message de résultats, erreur d'outil renvoyée avec `is_error`, première question avec la date et pas la suivante, `pause_turn` sans message de l'utilisateur, 10 appels au plus, échec qui laisse la conversation comme avant, une ligne `ai_usage` par question).
- Écran (navigateur, faux cœur) : sans clé, consentement puis envoi, étapes en direct, réponse en Markdown sûr (du HTML dans la réponse reste du texte), sources, ligne modèle · jetons · coût, erreur d'une demande, « Nouvelle conversation », `Ctrl J`, Maj Entrée.

Écarts et décisions prises seul :
- Sans clé, la question n'est pas envoyée et reste dans la zone de saisie ; sans accord au consentement, de même.
- Si la conversation est vidée pendant qu'une question tourne, la réponse tardive est ignorée par l'écran ; une nouvelle question tout de suite peut répondre « Claude répond encore à la question précédente. Réessaie dans un instant. » (`AI_BUSY`).
- Une question qui échoue, ou qui dépasse 10 appels, ne laisse rien dans la mémoire de la conversation. Chaque réponse reçue, y compris celles d'une suite `pause_turn`, est ajoutée telle quelle.
- La réponse affichée est le texte de la dernière série d'appels (pas les phrases d'introduction écrites entre deux appels d'outils).
- `get_portfolio_summary` donne une ligne par titre et par compte (un titre détenu sur deux comptes a deux lignes), la plus grosse valeur d'abord. `get_transactions` ne montre que les achats, ventes, dividendes et intérêts (pas les virements ni les paiements par carte). `get_instrument` refuse un ISIN inconnu de l'application.
- L'avertissement « pas de conseil d'investissement » sous les réponses est le pied du panneau (texte du plan), pas une ligne ajoutée à chaque réponse.
- `Ctrl J` ne fait rien pendant que la recherche (`Ctrl K`) est ouverte.
- L'outil `get_tax_year` n'existe pas encore (lot 21).

## Lot 20

À regarder (avec les vraies données, rien n'a pu être vu avec Trade Republic) :
- Les chiffres de `tax_year` pour l'année passée : ventes du CTO, prix moyen pondéré, moins-values reportées. À comparer avec l'IFU de Trade Republic quand l'écran Fiscalité sera là (lot 21).
- Le fichier `Documents\Mon suivi\fiscalite-<année>.csv` : ouvert dans Excel, il doit afficher les accents, les virgules décimales et les quatre blocs. Non vérifié dans Excel (le test contrôle seulement le BOM UTF-8, le séparateur `;` et les titres).
- `open_folder` n'a pas été appelée pour de vrai (elle aurait ouvert l'Explorateur) : seul le contrôle du chemin est testé.

Vérifié sans Trade Republic : tests chiffrés du § 6.2 (prix moyen 110,10 / 550,50 / 149,50 ; crypto V = 2500, part 600, plus-value 150, PTA 1400 puis V = 2000, part 560, plus-value 240, PTA 840 ; reports 2022 à 2025 ; seuil de 305 € ; PEA à cinq ans le 2027-03-15), plus des tests de plus (perte expirée après dix ans, résumé, simulation de vente, dividendes et intérêts, réglages de taux, export CSV, chemin autorisé pour `open_folder`).

Écarts et décisions prises seul :
- Intérêts des espèces : la formule du plan (brut = montant + impôts, net = montant) est celle d'un dividende, dont le montant est enregistré net. Le montant d'un intérêt est enregistré tel que le fichier le donne, donc avant impôt : j'ai pris brut = montant et net = montant − impôts pour cette ligne seulement (dans l'export d'exemple : 0,50 € d'intérêts, 0,15 € d'impôt). Les deux autres lignes suivent le plan.
- Une ligne de « Dividendes et intérêts » n'est écrite que s'il y a au moins une opération de ce type dans l'année.
- Cessions de crypto : si la valeur globale V vaut 0 (aucun cours connu), la part imputée est 0. Un actif sans cours Trade Republic connu vaut 0 dans V. « Exonéré » n'est affiché que s'il y a au moins une cession dans l'année.
- Valeur actuelle du PEA = valeur des titres détenus (les espèces du PEA ne sont pas suivies par l'application) ; versements = lignes `TRANSFER_IN` du PEA + versements d'avant Trade Republic (réglage). Les retraits du PEA ne sont pas déduits (le plan ne les prévoit pas).
- `tax_year` répond aussi `years` (années ayant au moins un achat, une vente, un dividende ou des intérêts) pour le sélecteur d'année du lot 21, et `summary` contient quelques champs de plus (nombre de ventes, gain crypto avant exonération, base imposable, moins-values imputées) dont l'écran a besoin.
- Les moins-values reportées affichent toutes les pertes créées jusqu'à l'année choisie, y compris celles déjà épuisées ou expirées.
- Les taux sont lus dans `tax.rate_ir.<année>` et `tax.rate_ps.<année>` ; un texte qui n'est pas un nombre positif est ignoré (taux par défaut : 12,8 % et 17,2 % jusqu'en 2025, 18,6 % depuis 2026).
- L'export ajoute des lignes de total, une ligne « Aucune … » quand un bloc est vide, et dans « Résumé » la base imposable, les moins-values imputées et les deux taux.

## Lot 21

À regarder, en lançant l'application avec les vraies données (rien n'a pu être vu avec Trade Republic) :
- La vue Fiscalité à côté de `maquettes/etape2/fiscalite.html` : année proposée, bandeau, 6 cases, ventes du CTO, cessions de crypto, dividendes et intérêts, moins-values à reporter, Mon PEA, « Si je vendais aujourd'hui », taux.
- **Taux à confirmer** : impôt sur le revenu 12,8 %, prélèvements sociaux 17,2 % jusqu'en 2025 et 18,6 % à partir de 2026. Les défauts du code sont inchangés ; corrige ceux de chaque année à l'écran si besoin (`remarques-lot21.md` non créé en ton absence).
- **Comparer le total des ventes du CTO de l'année passée avec l'IFU de Trade Republic** (si tu l'as) et noter l'écart. Seule une erreur de calcul par rapport au § 6.2 serait corrigée.
- Les champs du PEA : « Versements faits avant Trade Republic » et « Date d'ouverture » (enregistrés 500 ms après la dernière frappe). Vérifier la date du premier versement et le total des versements.
- « Exporter en CSV » puis « Ouvrir le dossier » : l'Explorateur doit s'ouvrir sur `Documents\Mon suivi\fiscalite-<année>.csv`. Jamais appelé pour de vrai.
- Dans l'assistant, une question de fiscalité doit afficher « A consulté : ta fiscalité <année> » (essai réel avec ta clé, comme les autres questions).

Vérifié sans Trade Republic : la vue a été affichée dans un navigateur avec un faux cœur (années, textes vides, crypto exonérée, PEA avant et après cinq ans, enregistrement des champs, message d'export et bouton « Ouvrir le dossier »), à côté de la maquette : disposition conforme, aucune erreur de console. Tests Rust de `get_tax_year` : définition stricte, étape affichée, réponse sans numéro de compte.

Décisions prises seul :
- Années du sélecteur : celles qui ont un achat, une vente, un dividende ou des intérêts. Tant que tu n'as pas choisi, si l'année par défaut (année précédente avant le 1er juin, sinon l'année en cours) n'a rien, la dernière année précédente qui a des opérations est montrée.
- La vue se recalcule à son ouverture, après une synchronisation, et au plus toutes les 2 s quand les cours bougent (valeur du PEA et simulation de vente).
- Textes ajoutés que le plan ne donne pas : après cinq ans « le gain serait soumis aux seuls prélèvements sociaux », « il n'y aurait pas de gain à imposer » si le PEA ne gagne rien, « Aucune ligne détenue sur le CTO. », « Ouverture du plan » à la place de « Premier versement » quand la date saisie l'emporte.
- Une moins-value qui n'est plus utilisable reste affichée, grisée.
- L'outil `get_tax_year` renvoie les nombres arrondis au centime (quantités à six décimales).

## Lot 22

À faire au retour :
- Installer `app\src-tauri\target\release\bundle\nsis\Vigie_0.2.0_x64-setup.exe`, application fermée, puis vérifier que les titres, les opérations, les alertes et les gains sont toujours là. Non fait : je n'ai ni installé ni lancé l'application.
- Deux dossiers d'installation existent sur ce PC, tous deux en 0.1.0 : `%LOCALAPPDATA%\Mon suivi` (ancien nom) et `%LOCALAPPDATA%\Vigie`. Le nouvel installeur concerne « Vigie ». Désinstaller « Mon suivi » sans cocher la suppression des données, et ne pas lancer les deux en même temps (même base).
- La base réelle est déjà en version 2 (probablement depuis le relevé du lot 15). La mise à niveau depuis la version 1 a été rejouée sur une copie reconstituée, sans perte (voir `mesures.md`).
- Mesures **à faire** dans l'application installée (voir `mesures.md`, « Étape 2 ») : ouverture du Bilan (< 300 ms), ouverture d'une fiche déjà consultée (< 300 ms), mémoire après 10 minutes dont une analyse Claude (< 250 Mo), et les trois mesures de l'étape 1 (pas plus de 10 % de plus).
- Un objectif non atteint est à noter, sans rien optimiser sans ton accord.

Décisions prises seul :
- Version `0.2.0` aussi dans `package-lock.json` et `Cargo.lock` (suite des trois fichiers demandés).
- Les temps du cœur ont été mesurés par un test temporaire sur une copie de ta base, gardée dans le dossier temporaire de la session puis supprimée ; seuls des durées, des nombres de lignes et des rapports impôt/montant ont été affichés. Ce test n'est pas commité.
- Sur tes données, l'impôt de chaque ligne d'intérêts vaut 30 à 38 % du montant enregistré : ce montant est donc bien le montant avant impôt, ce qui confirme le calcul des intérêts du lot 20.

## Claude avec l'abonnement (0.2.1)

À faire :
- Installer Claude Code (`irm https://claude.ai/install.ps1 | iex` dans PowerShell), ouvrir un nouveau terminal, lancer `claude auth login` avec ton compte Claude.
- Dans « Réglages de Claude » : vérifier « Connecté avec ton abonnement Claude Pro », puis « Tester la connexion ».
- Lancer une analyse, le brief et deux questions de suite ; regarder dans les réglages de claude.ai ce que cela consomme.

Non vérifié (aucun compte n'a été utilisé) :
- Qu'un compte Pro connecté soit bien reconnu (`claude auth status`) et accepté au début d'une demande. En cas de doute, l'application refuse la demande plutôt que de risquer une facturation.
- Le message affiché quand la limite de l'abonnement est atteinte.
- La qualité des analyses avec Claude Sonnet 5.5, choisi par défaut avec l'abonnement.

Décisions prises seul :
- Le choix « Abonnement » est pris par défaut tant qu'aucune clé n'est enregistrée ; avec une clé déjà enregistrée, rien ne change.
- Modèle par défaut avec l'abonnement : Sonnet 5.5, pour ménager les limites. Opus 5.5 reste au choix.
- Le consentement « Avant d'utiliser Claude » est redemandé pour l'abonnement, car les données partent sous d'autres conditions.
- Les coûts d'une demande faite avec l'abonnement sont enregistrés à zéro et affichés « compris dans ton abonnement ».

## Version 0.3.1 : publication pour Mac

Fait : `publier.yml` a un job `mac` (après `windows`) qui construit un paquet pour Mac Apple Silicon (pas Intel) signé avec la clé de mise à jour et l'ajoute à la Release ; `latest.json` reçoit les entrées Mac. Version 0.3.1 partout.

À valider :
- Le job `mac` réussit et la Release `v0.3.1` contient le `.dmg`, le `.app.tar.gz`, son `.sig`, et `latest.json` avec `windows-x86_64` et `darwin-aarch64`.
- Sur le Mac : installer le `.dmg`, puis vérifier à la version suivante que la mise à jour s'installe et que Vigie redémarre.

Décisions prises seul :
- Le job `mac` attend `windows`, pour que la Release existe déjà et que les deux jobs n'écrivent pas `latest.json` en même temps.
- Mac Apple Silicon seulement, à la demande : compilation deux fois plus courte et paquet plus léger. Un Mac Intel ne trouverait pas de mise à jour.
- Le job `mac` ne revérifie pas le numéro de version et ne réécrit pas les notes : le job Windows l'a fait.

## Mac (préparation du 2026-12-01)

Voir `mac.md`. Rien n'a été compilé ni lancé sur Mac ; le workflow GitHub n'a jamais tourné.

À faire avec un Mac :
- Lancer « Construire pour Mac » sur GitHub (ou construire sur place), installer le `.dmg`, ouvrir l'application non signée.
- Se connecter à Trade Republic, vérifier que le numéro et le code sont retrouvés après un redémarrage (trousseau).
- Essayer les raccourcis `⌘ K`, `⌘ J`, `⌘ 1`, `⌘ 2`, `⌘ 3`, puis les réglages de Claude (détection de `claude`).

Décisions prises seul :
- Les commandes de connexion à Claude Code utilisent le chemin complet du programme (aussi sous Windows), pour le cas où son dossier n'est pas dans le PATH.
- Les messages d'erreur de Claude Code renvoient vers les réglages au lieu de citer une commande.

## Lot 23

Fait : copie sans historique de l'ancien dépôt, relevés personnels remplacés par des relevés fictifs, documents nettoyés, `tr_discovery` écrit désormais dans `docs/tr-releves/` (ignoré par Git), `README.md` ajouté, vérification de publication lancée (script hors des deux dépôts).

Écarts avec le plan :
- `export.csv` : la ligne gardée `01a0620e` (versement au PEA) garde son identifiant, son compte et son type, mais son montant devient fictif (1 000 €). Le test ne lit pas ce montant.
- `timelineDetailV2.json` : l'achat fictif est 0,6 Air Liquide à 165,00 € dans le PEA (99,00 € + 1,00 € de frais = 100,00 €), plutôt qu'Apple, qui ne peut pas être dans un PEA.
- `compactPortfolioByType-ACC1.json` : la catégorie `cryptos` existait ; elle reçoit Bitcoin et Ethereum fictifs (le test exige des positions dans chaque catégorie).

À regarder :
- Les fiches de marché gardées (`instrument-*.json`, `stockDetails-*.json`) sont des données publiques, mais certaines ont été relevées sur des titres alors détenus. Rien n'indique dans le dépôt qu'ils l'étaient.

- Décision de l'utilisateur : le dossier `maquettes/` n'est pas publié (plus utile). Les plans y font encore référence ; les maquettes restent dans l'ancien dépôt privé.

## Lot 24

Fait : mode discret (§ 5.1 de `PLAN-3.md`). La touche `D` ou l'œil de la barre du haut masque les montants et les quantités de l'utilisateur (`•••• €`) dans toutes les vues, y compris les infobulles et les axes en euros de la courbe du Bilan et du graphique « Mes gains ». Les textes de Claude (brief, réponses de l'assistant) sont floutés. Le choix est enregistré (`ui.discret`) et lu avant le premier affichage.

Vérifié dans un navigateur avec de fausses données : Marchés (poste de travail et plein écran), Bilan, Fiche, Fiscalité ; seuls restent visibles les cours, les prix de revient unitaires, le prix d'une alerte, les objectifs des analystes, le dividende annoncé et le plafond légal du PEA ; `D` dans un champ écrit la lettre ; le mode est retrouvé au rechargement ; un second `D` réaffiche tout.

Décisions prises seul :
- Le champ « versements avant Trade Republic » de la Fiscalité est un montant de l'utilisateur : il est flouté en mode discret (le plan ne le citait pas).
- Les barres « Gain de chaque mois » et le calendrier gardent leurs hauteurs et leurs couleurs : ils ne montrent aucun chiffre.

À voir dans la vraie fenêtre : l'aspect du bouton à côté du total, et qu'aucun montant n'apparaît un instant au lancement.

## Lot 25

Fait : rapport imprimable du Bilan (§ 5.2 de `PLAN-3.md`). Le bouton « Exporter en PDF », à droite du titre « Gain de chaque jour », construit le rapport du périmètre et de l'année affichés dans `#rapport`, propose le nom `Vigie - Bilan <année> - <périmètre>` et ouvre l'impression (`window.print()` sous Windows, commande `print_page` sur Mac). Après l'impression ou l'annulation, le rapport est vidé et le titre de la fenêtre revient à « Vigie ». En mode discret, le bouton est désactivé.

Vérifié dans un navigateur avec de fausses données, en affichant la mise en page d'impression à l'écran : les cinq sections, la courbe, le tableau des mois avec son total, la répartition, les positions, le pied de page ; le nettoyage après impression ; le bouton en mode discret.

Décisions prises seul :
- La courbe ne montre que les jours de l'année choisie (toute la courbe si l'année a moins de deux points).
- Un mois commencé trop tard pour porter son nom sur l'axe n'en a pas.
- À l'impression, la page n'est plus limitée à la hauteur de la fenêtre (`body` est en `overflow: hidden` à l'écran), sinon le rapport s'arrêtait à la première page.

À voir dans la vraie fenêtre : l'aperçu d'impression de WebView2 (« Enregistrer au format PDF » ou « Microsoft Print to PDF »), le nom de fichier proposé, le découpage en pages A4, et la largeur du tableau des positions sur papier.

## Lot 27

Fait : mises à jour dans l'application (§ 4.2 et § 5.3 de `PLAN-3.md`). Module `tauri-plugin-updater` 2.14.1, appelé seulement depuis Rust (`update.rs` : `update_check`, `update_install`, `app_version`) ; Tauri reste en 2.12.7. Vérification 15 secondes après le lancement puis toutes les 6 heures (réglage `update.auto`) ; bandeau « Version x disponible » dans la barre du haut ; fenêtre « Mise à jour de Vigie » (notes en texte brut, progression, erreur) ; section « Version » dans le panneau d'état, avec « Rechercher maintenant ». Adresse : `https://github.com/NicolasEhrhard/Vigie-Trading/releases/latest/download/latest.json`.

Vérifié dans un navigateur avec de fausses réponses : bandeau après 15 s sans fenêtre automatique ; notes contenant du HTML affichées en texte ; progression 25 / 50 / 75 % puis « Installation… » ; boutons bloqués pendant l'installation ; échec affiché en rouge avec « Fermer » ; « Vigie est à jour. », erreur réseau et version trouvée depuis le panneau. Tests Rust : installer sans vérification préalable est refusé ; la version de `tauri.conf.json` est celle de `Cargo.toml`.

Écarts avec le plan :
- La mise à jour trouvée est gardée dans un état à part (`update::PendingUpdate`), enregistré par `.manage()`, plutôt que dans `AppState` : `state.rs` n'est pas modifié.
- Après un échec d'installation, le bandeau disparaît jusqu'à la prochaine vérification (la mise à jour gardée a été consommée).

La clé publique est encore `A_REMPLACER_AU_LOT_28` : une installation réelle échouera (« pas signée correctement ») jusqu'au lot 28.

## Lot 28

Fait : clé publique de signature posée dans `tauri.conf.json` (clé minisign `EB8675E764068195`), `tauri.publication.conf.json`, action `.github/workflows/publier.yml`, `app/NOUVEAUTES.md` et le mode d'emploi `app/docs/publier.md`. La clé privée et son mot de passe n'ont été ni lus ni copiés.

À faire par l'utilisateur avant la première publication : créer les secrets GitHub `TAURI_SIGNING_PRIVATE_KEY` et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (`publier.md`, partie 1). L'action n'a jamais tourné : à corriger au premier lancement si une étape échoue.

## Lot 29

Fait : version `0.3.0` dans `tauri.conf.json`, `package.json`, `package-lock.json`, `Cargo.toml` et `Cargo.lock` ; section `## 0.3.0` de `NOUVEAUTES.md` (vérifiée avec l'expression de l'action GitHub). L'export PDF de la Fiscalité (lot 26) n'a pas été fait, à la demande de l'utilisateur : les nouveautés ne le citent pas.

Reste à faire par l'utilisateur : fusionner `etape-3` dans `main`, pousser le tag `v0.3.0`, suivre l'action « Publier une version », installer la 0.3.0 à la main une fois, puis essayer la mise à jour automatique avec une 0.3.1.

## Lot 31

Fait : canal rapide autorisé dans `tauri.conf.json` ; version construite et installée par-dessus la 0.3.9 (même numéro). Mesures avant et après dans `mesures.md`. La fiche n'a pas été allégée (64 ms en médiane).

La Vigie installée est maintenant cette version de travail, et non la 0.3.9 publiée.

Objectifs de l'étape 2 encore non atteints : lancement (661 ms pour 590 ms), mémoire sans analyse (224 à 232 Mo pour 200 Mo), un changement de titre sur 40 au-dessus de 150 ms.

Avant le lot 31 : `cargo fmt --check` échouait sur `commands.rs` ; corrigé dans un commit à part.

## Lot 32

Fait : icône dans la zone de notification (infobulle, menu, clic gauche), réglage « Garder Vigie dans la zone de notification quand je ferme la fenêtre » (décoché au départ), mode discret partagé.

Vu dans la vraie application, sous Windows :
- l'infobulle suit le carré du gain du jour (au plus quelques secondes de retard) ;
- la touche D la fait passer à « Mode discret » en moins de 6 secondes, et inversement ;
- le clic gauche fait revenir la fenêtre, réduite ou cachée ;
- réglage coché : la croix cache la fenêtre, Vigie et l'icône restent ; une alerte de prix créée fenêtre cachée s'est déclenchée ;
- réglage décoché : la croix quitte Vigie et l'icône disparaît.

L'alerte d'essai et les deux réglages créés pendant ces essais ont été retirés de la base ensuite.

Vu au lot 38, réglage coché : « Ouvrir Vigie », la case « Mode discret » et son effet dans la fenêtre, « Quitter Vigie ».

À voir (non vérifié) :
- le menu du clic droit avec le réglage décoché : essayé seulement réglage coché ;
- la notification « Vigie continue de veiller dans la zone de notification. » à l'écran : elle n'est envoyée qu'une fois, et son affichage n'a pas été confirmé ;
- « Hors ligne » et « En attente des cours » : il faut une coupure ou des cours qui tardent (couverts par les tests seulement) ;
- une alerte de prix franchie par un cours reçu fenêtre cachée : il faut que le marché passe le seuil pendant ce temps (seule la vérification à la création a été essayée) ;
- sur Mac (aucun Mac ici) : le texte à côté de l'icône, le clic, et le retour de la fenêtre cachée depuis le Dock.

Décisions prises seul :
- un réglage de plus, `tray.notice_shown`, pour ne dire la notification qu'une fois ;
- le réglage est dans une nouvelle section « Fenêtre » du panneau d'état ;
- « Hors ligne » pour tout état autre que connecté, reconnexion comprise ; le mode discret l'emporte sur le reste.

## Lot 33

Fait : relevé Yahoo (`yahoo-samples/`, `yahoo-correspondances.md`). Pas d'arrêt : les BPA publiés sont là, et deux des trois ETF donnent leurs 10 premières lignes.

Ce que Yahoo ne donne pas, et qui changera l'écran des lots suivants :
- le chiffre d'affaires attendu d'un trimestre déjà publié : l'infobulle n'aura « attendu » sur cette ligne que pour la prochaine publication ;
- les résultats de plus de 4 trimestres : les bulles plus anciennes n'auront que la date ;
- le secours sans jeton ne donne aucun BPA : si `quoteSummary` est refusé un jour, il ne reste que le chiffre d'affaires ;
- les lignes d'un ETF synthétique (`CW8.PA`) : seuls ses secteurs sont connus ;
- la répartition par pays des ETF.

Décisions prises seul :
- règle du symbole : le premier qui a des BPA (action) ou des lignes, à défaut des secteurs (ETF) ; sans aucun, la réponse du premier est gardée 24 heures ;
- au lot 34, un client réseau réservé à Yahoo, avec ses propres cookies : celui des cours n'en garde pas, contrairement à ce que dit le plan.

## Lot 34

Fait : migration de la base en version 4, résultats et fonds demandés à Yahoo (au plus une fois par jour et par titre, et le lendemain des résultats), dates passées de Trade Republic, commande `chart_events` et évènement `events-updated`. Rien ne se voit encore à l'écran (lot 35).

Vérifié par les tests : migration d'une base en version 3 avec deux alertes ; résultats datés, attendus et surprises à partir des relevés. Un appel réel à Yahoo, sur des symboles publics, a obtenu le jeton et retenu le bon symbole.

Vu au lot 38 : la vraie base, sauvegardée avant (`%APPDATA%\mon-suivi-avant-v4`), a été migrée et Vigie s'ouvre normalement. Une Vigie 0.3.9 réinstallée ne saurait plus lire les alertes.

À voir (non vérifié) :
- le secours sans jeton face à un vrai refus de Yahoo : un refus ne se provoque pas.

Décisions prises seul :
- trois champs de plus que le § 5.3 : la fin du trimestre (pour « trimestre clos fin … ») et les deux surprises ;
- un résultat sans date de publication (secours seulement) est placé sur la première date de Trade Republic dans les 90 jours après la fin du trimestre, sinon laissé de côté ;
- les attendus de la prochaine publication ne sont rattachés à une date de Trade Republic qu'à 7 jours au plus ;
- `chart_events` relit aussi la fiche détaillée de Trade Republic d'une action quand elle a plus d'un jour : sans elle, ni dates ni dividendes pour un titre dont la fiche n'a jamais été ouverte ;
- une réponse de Yahoo moins complète ne remplace jamais celle gardée ;
- un appel raté n'est pas retenté avant 24 heures, tant que Vigie reste ouverte ;
- les alertes de prix passent déjà par la nouvelle table, sans changement visible ; son journal reste vide jusqu'au lot 36.

## Lot 35

Fait : élément « Résultats et dividendes » du graphique central, bulles « E » et « D » et leurs infobulles, réglages « Résultats » et « Dividendes ».

Vérifié dans un navigateur avec des données inventées : alignement en Jour et en Semaine, défilement et zoom, publication à venir visible en 6M et absente en 1 h, couleurs, textes des infobulles (y compris près du bord gauche), clic puis Échap ou clic ailleurs, retrait et ajout, aucune bulle sur un ETF ni sur une crypto, mode discret, arrivée de nouvelles données.

Vu au lot 38 dans la vraie fenêtre : les bulles d'une vraie action et leurs infobulles, en Jour et en Semaine, en plein écran, sur une action américaine, en thème sombre, en fenêtre étroite et en glissant le séparateur des volets.

À voir (non vérifié) :
- l'arrivée des bulles quand rien n'est encore gardé pour le titre : cela ne se voit qu'à la toute première ouverture d'une action ;
- une date tombant près d'un jour férié propre à une autre place : le placement n'a pas été contrôlé jour par jour.

Décisions prises seul :
- l'élément est ajouté une fois aux listes d'indicateurs déjà enregistrées ; retiré ensuite, il ne revient pas seul ;
- sur un ETF ou une crypto, ni pastille ni proposition dans le menu d'ajout ;
- un dividende à venir dit « détachement le … » au lieu de « détaché le … » ;
- le pointillé ne marque que les résultats à venir ; un « D » reste plein ; un BPA égal à l'attendu donne une bulle grise ;
- un jour sans bougie va sur la bougie d'avant en Jour et Semaine, sur la suivante aux unités plus courtes ;
- la marge de droite n'est ajoutée qu'aux périodes jusqu'à 6M, en Jour et Semaine, quand les résultats sont cochés ; après un retrait, elle reste jusqu'au prochain choix de période ;
- la molette au-dessus d'une bulle ne zoome pas.

## Lot 36

Fait : alertes de toutes les sortes (§ 5.4), liste « Me prévenir quand… » du panneau d'un titre, panneau « Alertes » (cloche, Ctrl K), journal des alertes déclenchées.

Vérifié par les tests Rust : chaque sorte aux bonnes et aux mauvaises valeurs, réarmement, alerte sans réarmement une seule fois, texte en mode discret, reprise d'une ancienne alerte de prix par la migration.
Vérifié dans un navigateur avec des données inventées : création de chaque sorte, état grisé « Déclenchée le … », suppression, alerte du portefeuille, point de la cloche, « Dernières alertes » et ouverture du titre, palette, Échap et clic ailleurs, mode discret, thème sombre, fenêtre de 1024 de large.

Vu au lot 38 dans la vraie fenêtre : la notification Windows d'une alerte de prix et son état « Déclenchée le … », « Dernières alertes » sous la cloche, le texte sans chiffre en mode discret, l'alerte du portefeuille.

À voir (non vérifié) :
- une alerte de prix créée en 0.3.9 toujours là après la mise à niveau : à regarder sous la cloche s'il y en avait (la reprise est couverte par un test) ;
- une notification envoyée pendant que la fenêtre est cachée dans la zone de notification : il faut qu'un seuil soit franchi à ce moment-là ;
- les alertes qui lisent les bougies (recul, RSI, moyennes, plus haut et plus bas, volume), y compris sur une cotation en devise étrangère : il faut une nouvelle clôture et un titre qui remplisse la condition ;
- le contrôle des résultats à 8 h : il faut une publication proche.

Décisions prises seul, calcul :
- le « jour » d'une alerte est celui de la dernière donnée, pas de l'horloge : un cours de la veille revu le matin ou le week-end ne la redéclenche pas ;
- RSI et croisement des moyennes : clôtures terminées seulement ; le volume compte la bougie du jour ; des bougies de plus de 7 jours sont ignorées ;
- le croisement n'est regardé que sur la dernière bougie terminée : il est manqué si l'application reste fermée plusieurs jours ;
- cotation en devise étrangère : la variation du jour du prix Trade Republic est appliquée à la dernière clôture pour la comparer à l'année ;
- les résultats sont aussi contrôlés au lancement quand il est plus de 8 h ; l'alerte du portefeuille attend un prix du jour ;
- une alerte est contrôlée dès sa création, et les bougies par jour de son titre sont complétées ;
- il n'y a qu'une alerte de portefeuille : une nouvelle remplace l'ancienne ;
- pour un croisement ou un volume, « Déclenchée le » donne le jour de la bougie.

Décisions prises seul, écran :
- gain et perte sont deux choix de la liste, proposés seulement sur un titre détenu ; « des résultats approchent » seulement sur une action ;
- RSI (30 et 70) et moyennes (50 et 200) sans champ ; volume prérempli à 2, résultats à 3 jours ;
- « nouveau plus haut ou plus bas » crée deux alertes, listées et supprimées séparément ;
- une valeur refusée (un recul de 100 %, par exemple) reste dans le champ, sans message ;
- « Alertes » apparaît dans la palette dès trois lettres tapées ;
- en mode discret, les seuils de gain, de perte et de portefeuille sont masqués, et leurs lignes du journal disent « Une alerte de ton portefeuille s'est déclenchée. » ;
- après suppression de l'alerte du portefeuille, son champ garde le dernier pourcentage saisi.

## Lot 37

Fait : « Pourquoi ? » dans le détail du gain du jour, clic sur une notification de variation du jour, section « À venir » du Bilan, dividendes attendus sur 12 mois.

Vérifié par les tests Rust : agenda trié par date sur les relevés (rien pour une crypto), évènements de la veille au lendemain, dividendes par action rapportés à une quantité doublée, titre désigné par le clic sur une notification.
Vérifié dans un navigateur avec des données inventées : bouton au-delà de ±3 % seulement, bloc déplié, ouverture d'un article, question préremplie et non envoyée, message quand les actualités sont désactivées, ouverture par l'évènement du clic, agenda, barres et infobulle, mode discret, fenêtre de 1000 de large.

Vu au lot 38 avec le compte réel : le clic sur une notification de variation du jour, fenêtre ouverte puis réduite ; la section « À venir » ; les dividendes attendus, plausibles et masqués en mode discret ; « Pourquoi ? » et « Demander à Claude ».

À voir (non vérifié) :
- le clic sur la notification quand la fenêtre est cachée dans la zone de notification : il faut qu'une variation la déclenche à ce moment-là.

Limites :
- le clic n'ouvre le détail que sur la notification encore affichée : une fois rangée dans le centre de notifications, Windows ne le signale plus à l'application (greffon utilisé, aucune dépendance ajoutée) ;
- une alerte de variation de moins de 3 % ouvre sa ligne dépliée, sans que la ligne ait son bouton le reste du temps.

Décisions prises seul :
- « variation du jour » = celle du cours, pas le gain de la ligne : un chiffre de marché, visible en mode discret ;
- la notification d'un titre non détenu (donc sans ligne) ouvre le titre ;
- l'agenda « Tous » montre les titres détenus puis suivis ; PEA, CTO et Crypto, seulement les titres détenus dans ce compte ;
- à l'ouverture du Bilan, les fiches Trade Republic des actions détenues et suivies vieilles de plus d'un jour sont redemandées, l'une après l'autre ;
- les barres commencent au mois en cours ; chaque dividende est rangé à son mois ;
- en mode discret, le montant attendu est masqué et les barres disparaissent ; sans dividende reçu depuis un an, la partie n'est pas affichée ;
- textes ajoutés : « Recherche… » et « Aucun titre de presse ces 48 dernières heures. » ;
- la liste de l'agenda défile au-delà d'une dizaine de lignes.

## Lot 38

Version construite, installée et essayée avec le compte réel. Les points restants sont sous les lots 32 à 37, chacun avec sa raison. Après correction, plus aucune nouvelle erreur 404.

Défauts trouvés dans la vraie fenêtre et corrigés :
- le panneau d'état se remplissait d'erreurs « HTTP 404 » de Yahoo (résultats et fonds), pour des symboles sur lesquels Yahoo n'a rien : un 404 n'est plus noté comme une erreur ; les autres refus le restent ;
- quand aucun symbole d'un titre n'avait de données, rien n'était retenu et tout était redemandé à chaque lancement : une réponse vide est gardée 24 heures.

Décision prise seul : le § 4.1 demande une ligne pour toute erreur ; un 404 est compris comme une donnée qui manque, dont le plan ne veut aucun message à l'écran.

## Lot 39

Fait : « Vue de l'intérieur » dans la répartition par secteur du Bilan, et tableau « Exposition réelle par société » avec la mention de recouvrement (`domain/lookthrough.rs`).

Vérifié par les tests Rust : poids des secteurs ramenés à 100 %, « Autres actifs », ETF sans données, association par symbole puis par nom, recouvrement, table des secteurs Trade Republic, et la lecture de la base jusqu'à la vue.
Vérifié dans un navigateur avec des données inventées (2 ETF Monde et une action présente dans les deux) : bascule, tableau, mention de recouvrement, mode discret, thèmes sombre et clair.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : les secteurs et les sociétés de tes ETF, une fois leurs données reçues de Yahoo ;
- une même société citée deux fois dans le tableau (nom ou symbole trop différents entre Trade Republic et Yahoo).

La base contient deux secteurs absents du tableau du § 5.6, `largecap` et `multiple` : ils comptent « Non classé ».

Décisions prises seul :
- le tableau n'apparaît qu'avec « Vue de l'intérieur » ; la bascule revient sur « Telle quelle » à chaque lancement ;
- pas de bascule sans ETF détenu, pas de tableau sans société à montrer ;
- « Autres actifs » est la part du fonds qui n'est pas en actions (`stockPosition`) ;
- comme « Telle quelle », le graphique garde 7 groupes au plus : les plus petits secteurs vont dans « Autres » ;
- une « ligne » est un titre, quel que soit le nombre de comptes qui le détiennent ;
- la comparaison des noms ignore aussi la ponctuation ;
- une société connue par les seuls ETF garde le nom de Yahoo, sans « Class A/B/C » ; ses classes d'actions sont additionnées.

## Lot 40

Fait : section « Risque » du Bilan, après « Répartition » (`domain/risk.rs`) : indicateurs sur 1 an et depuis l'origine, concentration, exposition par devise, tableau par ligne et grille des corrélations.

Vérifié par les tests Rust : volatilité, pire baisse, bêta et corrélation sur des séries calculables à la main, un apport ou un retrait ne compte pas comme un rendement, seuil de 60 jours, ligne à l'historique trop court, et la lecture de la base jusqu'à la vue.
Vérifié dans un navigateur avec des données inventées : la section, l'infobulle de la grille, mode discret (seuls les montants par devise sont masqués), thèmes sombre et clair, message « Il faut au moins 60 jours d'historique. ».
Temps de `bilan_get` noté dans `mesures.md` : sous la limite de 50 ms, le risque reste dans cette commande.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : les valeurs, et le bêta qui n'apparaît qu'une fois les cours de l'indice reçus ;
- tant que l'historique fait moins d'un an, « Sur 1 an » et « Depuis l'origine » donnent la même chose.

Décisions prises seul :
- seuls les jours clos comptent, pas aujourd'hui ;
- hors du périmètre Crypto, seuls les jours de semaine comptent : ce qui bouge le week-end compte le lundi, un jour férié compte comme un jour sans mouvement ;
- l'écart type est celui d'un échantillon (diviseur n − 1) ; les lignes de crypto-monnaies sont ramenées à l'année avec √365 ;
- les cours de l'indice sont demandés en tâche de fond, au plus une fois par heure : l'écran n'attend jamais le réseau ;
- une ligne demande 60 rendements à elle pour sa volatilité, 60 jours communs pour son bêta et ses corrélations (case grise sinon) ;
- la contribution au risque utilise le bêta du portefeuille sur 1 an ;
- devise d'une ligne : celle du fonds pour un ETF, sinon celle de la première source, « Inconnue » à défaut ; 7 groupes au plus ;
- les chiffres par ligne sont dans la devise de la bourse choisie, sans conversion ;
- l'aide du bêta reprend la valeur réelle ; la phrase sur le nombre de lignes n'apparaît pas avec une seule ligne.

Limite de la formule du § 5.7 : un gros achat sur un très petit portefeuille peut donner un rendement du jour extrême, le mouvement des titres achetés étant rapporté à la valeur de la veille.

## Lot 41

Fait : section « Ce que ça coûte » du Bilan, après « Risque », et la même section dans le PDF, après les positions (`domain/costs.rs`).

Vérifié par les tests Rust : frais courants d'un ETF détenu la moitié de l'année, achats et vente dans l'année, TER absent, totaux, part des gains, coût de sortie, et la lecture de la base jusqu'à la vue.
Vérifié dans un navigateur avec des données inventées : le tableau, les deux phrases, le mode discret (montants masqués, pourcentage visible), thèmes sombre et clair, et le contenu du PDF (aspect regardé en appliquant les règles d'impression à l'écran, pas dans l'aperçu d'impression).
Pas refait : la mesure du temps de `bilan_get` du lot 40, alors que cette commande calcule maintenant aussi l'impôt estimé de chaque année.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : les frais courants (Trade Republic donne-t-il le TER de chaque ETF ?) et l'impôt estimé, à comparer avec « Impôt restant estimé » de la Fiscalité pour la même année (périmètre « Tous ») ;
- le coût de sortie, qui demande Trade Republic connecté ;
- la section dans le vrai PDF.

Décisions prises seul :
- le total additionne tous les postes affichés, impôt estimé et coût de sortie compris ;
- le coût de sortie ne figure que pour l'année en cours et « Depuis l'origine » ;
- « Depuis l'origine » additionne l'impôt restant estimé de chaque année, même si tu l'as déjà payé ensuite ;
- l'impôt estimé d'un périmètre est calculé avec les seules opérations de ce type de compte : la somme des périmètres peut différer de « Tous » ;
- frais courants : chaque jour détenu, week-ends et aujourd'hui compris, avec le dernier cours connu ;
- coût de sortie : écart entre la valeur comptée par Trade Republic et son cours vendeur, jamais négatif ; une ligne sans cours en direct n'est pas comptée, « — » si aucune ne l'est ;
- « Part de tes gains » utilise le gain « Depuis l'origine » du haut du Bilan ; les intérêts n'y sont pas, alors que leur impôt compte dans le total ;
- « Au rythme actuel » : seuls les ETF au TER connu ; la phrase disparaît s'il n'y en a aucun ;
- phrase écrite « les frais courants de tes ETF coûtent … sur 12 mois ».

## Lot 42

Fait : section « Simuler une vente » de la Fiscalité (ligne du CTO, crypto, retrait du PEA), avec les fonctions `simulate_cto`, `simulate_crypto`, `simulate_pea` et la commande `tax_simulate`.

Vérifié par les tests Rust : imputation partielle sur les moins-values reportées, compensation avec le résultat de l'année dans les deux sens, seuil de 305 € franchi, prix d'acquisition restant, retrait du PEA avant et après cinq ans, et la commande depuis la base, qui n'écrit rien.
Vérifié dans un navigateur avec des données inventées (faux calcul) : chaque type de simulation, curseur et champ synchronisés, quantité ramenée à ce qui est détenu, reste de la vue inchangé, mode discret (montants et quantités masqués, simulateur utilisable), messages quand il n'y a rien à vendre, thèmes sombre et clair.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : les trois simulations, et leur cohérence avec « Si je vendais aujourd'hui » et « Mon PEA » ;
- le masquage des champs en mode discret.

Décisions prises seul :
- les taux sont ceux de l'année en cours, quelle que soit l'année affichée en haut ;
- le prix de vente est « quantité × cours », sans frais d'ordre ;
- l'impôt supplémentaire est le PFU sur la variation du résultat imposable, sans les retenues déjà faites ; pour une moins-value : « Impôt en moins » ;
- lignes ajoutées pour expliquer le résultat : résultat déjà réalisé, montants imputés, cessions de l'année, et la phrase quand les cessions restent exonérées ;
- crypto : le titre vendu compte au cours saisi dans la valeur du portefeuille, les autres au cours actuel ;
- PEA en perte : part de gain négative, aucun impôt ;
- le reste à reporter comprend les moins-values dont c'est la dernière année ;
- rien n'est gardé : changer de ligne ou de type remet les valeurs du moment ;
- en mode discret, les champs de quantité et de montant affichent un point par caractère et la position du curseur reste visible.

## Lot 43

Fait : section « PFU ou barème » de la Fiscalité (taux marginal gardé dans `tax.tmi`), avertissement et mention « Dernière année d'usage » pour les moins-values, compte à rebours des cinq ans du PEA, notification Windows le jour des cinq ans.

Vérifié par les tests Rust : un cas chiffré à la main (taux de 0, 11 et 30 %, avec une moins-value), reste non utilisable après l'année, compte à rebours (dont une fin de mois), comparaison et échéances lues depuis la base, notification donnée une seule fois (en changeant la date d'ouverture dans les réglages de test), ni la veille ni le lendemain.
Vérifié dans un navigateur avec des données inventées (faux calcul) : comparaison et phrase de l'écart, aucun taux choisi, avertissement et mention en laiton, « dans … » et « depuis le … », mode discret, thèmes clair et sombre.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : la comparaison, et la date des cinq ans avec son compte à rebours ;
- la notification Windows elle-même (seule la décision de l'envoyer est testée).

Décisions prises seul :
- aucun taux marginal n'est choisi d'avance : la liste propose « Choisis », et la comparaison n'apparaît qu'ensuite ;
- les deux impôts sont affichés avant déduction des retenues déjà faites (elles sont les mêmes dans les deux cas) ; ils diffèrent donc de « Impôt restant estimé » ;
- le « taux IR du PFU » et les prélèvements sociaux sont ceux de « Taux utilisés », pour l'année affichée ;
- l'avertissement porte sur l'année en cours, quelle que soit l'année affichée ;
- la notification n'est regardée qu'une fois par jour, à partir de 8 h : si Vigie n'est pas ouverte le jour des cinq ans, elle ne part pas ;
- une fois partie, elle ne repart plus, même si la date d'ouverture est corrigée ;
- la comparaison et les échéances ne sont ni dans l'export CSV ni dans ce que Claude lit.

## Répartition : camembert et secteurs (demande du 2026-12-04)

Fait : la répartition du Bilan est un camembert ; le secteur d'une action vient de Yahoo (`assetProfile`), à défaut de Trade Republic ; l'or et l'argent physiques sont des « Métaux précieux ».

Cause des « Non classé » : des fiches relues par une ancienne version, sans leur secteur, comptaient comme à jour pendant 7 jours. Une fiche qui n'a jamais été gardée est maintenant relue.

Vérifié par les tests Rust, et à l'écran dans un navigateur avec des données inventées (camembert, survol, thèmes sombre et clair).

À voir dans la vraie fenêtre : après une synchronisation, plus de « Non classé » sur les actions détenues (les secteurs de Yahoo arrivent quelques secondes après).

Écarts avec `PLAN-4.md`, à la demande de l'utilisateur : module `assetProfile` ajouté (§ 4.1), secteurs sans regroupement dans « Autres » (§ 5.6), catégorie « Métaux précieux ». Au-delà de huit couleurs, les plus petits secteurs font une seule part grise du camembert, mais restent détaillés dans la liste.

## Répartition : pays des ETF (demande du 2026-12-04)

Fait : chaque ETF est réparti entre ses pays (service `etfDetails` de Trade Republic, relu tous les 7 jours, gardé dans `market_documents` avec la source `TR` et l'ISIN pour symbole). La bascule « Telle quelle / Vue de l'intérieur » est retirée : les secteurs et les pays sont toujours ceux de l'intérieur des ETF.

- « Autres pays » : la part que Trade Republic ne détaille pas (environ 5 % d'un ETF Monde).
- Un ETF synthétique n'a pas de pays : ceux d'un ETF physique du même indice sont utilisés et l'écran le dit « Estimation ». Références (`REFERENCES` dans `lookthrough.rs`) : MSCI World `IE00B4L5Y983`, MSCI AC World `IE00B6R52259`, STOXX Europe 600 `DE0002635307` (ajouté le 2026-12-09 pour « Stoxx Europe 600 EUR (acc) », 1 630 € « non communiqués » ; ces deux derniers ISIN ne sont pas encore vérifiés auprès de Trade Republic).
- Un ETF synthétique d'un autre indice reste « ETF (pays non communiqués) ».
- Forme de la réponse : `exposure.countryExposure[]`, `name` et `weightage` (de 0 à 1) ; `underlyingIndex`. Relevé par `cargo run --example tr_discovery -- composition`.

Vérifié sur une copie de la base avec les réponses du relevé. À voir dans la vraie fenêtre.

Écarts avec `PLAN-4.md`, à la demande de l'utilisateur : nouvelle demande à Trade Republic (§ 4.2), pays des ETF (§ 1), bascule retirée (§ 5.6).

## Ligne de comparaison sur le grand graphique (demande du 2026-12-04)

Fait : « Comparer » (MSCI World, S&P 500, CAC 40, ou un titre de la recherche), commande `compare_data`, réglage `ui.compare`. L’axe reste en prix : la comparaison est mise à l’échelle du titre à partir de la première bougie affichée (le mode « pourcentage » de la bibliothèque aurait décalé les moyennes et le prix de revient).

Vérifié par `npm run build`, les tests Rust et un essai dans un navigateur avec des données inventées (faux calcul). Les appels réels (Yahoo, recherche Trade Republic) ne sont pas essayés.

À voir dans la vraie fenêtre :

- le MSCI World sur une action, en jour, en semaine et en intraday ;
- un titre jamais ouvert, choisi par la recherche ;
- une action américaine : en intraday la ligne reste plate hors des heures européennes, et la note du change s’affiche si les devises diffèrent.

## Lot 45

Fait : onglet « Miroir » (Ctrl 5, et « Miroir » dans la recherche Ctrl K), six sections, bouton « Demander à Claude de commenter mon miroir » (commande `mirror_get`, réglage `ui.miroirScope`). Fait à la demande de l'utilisateur **avant le lot 44**, qui reste à faire.

Texte envoyé à Claude (chiffres inventés ici ; une section sans assez d'opérations n'y figure pas) :

```
Commente ces mesures de comportement d'un investisseur particulier, en français, de façon neutre et pédagogique. N'indique aucun titre à acheter ou vendre et ne donne aucun conseil d'investissement personnalisé.

- Les jours de vente, 42 % des lignes en gain ont été vendues, contre 11 % de celles en perte.
- Trois mois après une vente, la variation médiane du cours est de +4,2 %.
- 32 % des achats ont été faits après une hausse de plus de 10 % sur les 20 jours de bourse précédents.
- Renforcements d'une ligne déjà détenue : 7 sous le prix de revient, 3 au-dessus.
- Durée médiane de détention des positions entièrement vendues : en gain, 4 mois ; en perte, 11 mois.
- Rythme sur 12 mois : 3,3 opérations d'achat ou de vente par mois en moyenne.
```

Ce texte part seul, dans une nouvelle conversation, **sans les outils** qui lisent le portefeuille et sans recherche web : Claude ne peut rien lire d'autre. La date du jour n'y est pas ajoutée. Les questions posées ensuite dans la même conversation redonnent à Claude ses outils, comme d'habitude.

Vérifié par les tests Rust : chaque chiffre principal calculé à la main sur des opérations inventées, position soldée en plusieurs ventes, second achat le jour du premier, seuils « pas assez d'opérations », texte envoyé sans montant, nom ni date, requête sans outil.
Vérifié dans un navigateur avec des données inventées (faux calcul) : les six sections et leurs détails, « Pas encore assez d'opérations pour le dire. », mode discret, sans accès à Claude, Ctrl 5, recherche, envoi à l'assistant, thèmes sombre et clair, barre du haut à 1200 px.

À voir dans la vraie fenêtre (non vérifié) :
- avec le compte réel : les six chiffres, et le nombre de jours de vente laissés de côté ;
- la réponse de Claude, par la clé et par l'abonnement.

Décisions prises seul :
- seuil des 5 évènements : ventes de lignes (1), ventes avec un cours à 3 mois (2), achats mesurables (3), renforcements (4), positions soldées (5), opérations des 12 derniers mois (6) ;
- les actions reçues sans paiement comptent dans le prix de revient, mais ne sont pas des achats ;
- Trade Republic ne donne qu'un an de cours : un jour de vente où une ligne gardée n'a pas de clôture à moins de 7 jours est écarté en entier (1), pour ne pas compter les ventes sans les lignes gardées ; le nombre de jours écartés est affiché dans le détail ;
- « Après tes ventes » : la variation est mesurée depuis le prix de vente réellement reçu (frais déduits), pour que le pourcentage et « Si tu avais gardé » disent la même chose ; une division d'actions entre-temps fausserait la ligne ;
- « Acheter après une hausse » : bougies par jour du graphique, à défaut les clôtures Trade Republic ;
- gain ou perte d'une position soldée sans les dividendes ; « mois » à partir de 60 jours ;
- la rotation et les frais sont ceux de l'année civile en cours ;
- `assistant_send` reçoit un paramètre `alone`, pour que seuls les chiffres du miroir partent.

## Lot 44

Relevé **validé** par toi (« Je valide tout »), avec les cinq points de « Ce qui a été décidé ». Tu as aussi demandé de faire le **lot 26** (rapport PDF de la Fiscalité), écarté jusque-là.

Fait :
- section « Pour ta déclaration <année> » dans la Fiscalité (année terminée seulement) : cases 2042 et 2042-C, impôts retenus à part, 2086, 2074 si des moins-values antérieures sont imputées, rappel 3916 ;
- la même chose en dernier bloc de l'export CSV ;
- lot 26 : bouton « Exporter en PDF » (désactivé en mode discret), rapport « Fiscalité <année> » avec la déclaration en dernière section ;
- frais des ventes de crypto corrigés comme la notice 2086 : **la plus-value d'une vente de crypto avec frais peut changer d'un peu** par rapport aux versions précédentes, à l'écran comme dans le CSV.

Vérifié par les tests Rust (opérations inventées) : les cases et leurs montants, les lignes de la 2086 avec et sans frais, année exonérée, année en perte, 2074 avec une perte imputée en entier ou en partie, rien pour une année non terminée, le bloc du CSV.
Vérifié dans un navigateur avec des données inventées (calculées par le code Rust) : la section, 7 cessions en deux tableaux, mode discret, section cachée sans déclaration, et le rapport PDF (contenu, puis mise en page avec les styles d'impression appliqués à l'écran).

À voir dans la vraie fenêtre (non vérifié) :
- « Exporter en PDF » : la fenêtre d'impression, le nom de fichier proposé, les sauts de page ;
- avec le compte réel : les montants des cases face à l'IFU, et les noms des cryptos dans la 2086.

Décisions prises seul :
- « Moins-value 2025 » (3VH) est écrit « Moins-value de l'année », pour que le libellé reste juste les autres années ;
- une case sans rien à y mettre n'est pas affichée ; 2AB, 2CK et 2BH ne le sont que s'il y a des dividendes du CTO ou des intérêts ;
- la 2086 est coupée en tableaux de 5 cessions, les totaux à part ;
- le PDF ajoute une ligne « Taux utilisés » sous le résumé.

Pour le lot 46 : les nouveautés de la 0.4.0 peuvent citer la déclaration et le PDF de la Fiscalité.

Relevé fait dans les formulaires et notices des **revenus 2025** (déclarés en 2026), les derniers publiés sur impots.gouv.fr. « Brochure » = Brochure pratique 2026 (page imprimée) ; pour les formulaires, page du PDF.

### Cases à valider

| Case | Libellé officiel | Ce que Vigie y met | Source (notice, année, page) |
|---|---|---|---|
| **2DC** (2042) | Revenus des actions et parts (abattement de 40 % si option barème) | Dividendes bruts du CTO. Jamais ceux du PEA | 2042 (2025), p. 3 ; brochure p. 125 |
| **2TR** (2042) | Intérêts et autres produits de placement à revenu fixe | Intérêts des espèces, avant impôt | 2042 (2025), p. 3 ; brochure p. 127 |
| **2AB** (2042) | Crédits d'impôt sur valeurs étrangères | **Pas de montant** : « à reprendre de l'IFU » | 2042 (2025), p. 3 ; brochure p. 134 |
| **2CK** (2042) | Prélèvement forfaitaire non libératoire déjà versé | **Pas de montant** : « à reprendre de l'IFU » | 2042 (2025), p. 3 ; brochure p. 123 et 134 |
| **2BH** (2042) | Revenus déjà soumis aux prélèvements sociaux avec CSG déductible si option barème | **Pas de montant** : « à reprendre de l'IFU » | 2042 (2025), p. 3 ; brochure p. 132 |
| **3VG** (2042-C) | Gains de cession de valeurs mobilières : plus-value avant abattement | Résultat des ventes du CTO moins les moins-values antérieures imputées, s'il est positif | 2042-C (2025), p. 2 ; brochure p. 138 |
| **3VH** (2042-C) | Moins-value 2025 | Perte nette des ventes de l'année seule, sans les moins-values des années d'avant | 2042-C (2025), p. 2 ; brochure p. 142 |
| **3AN** (2042-C) | Cession d'actifs numériques, report de la 2086 : plus-value | Résultat des cessions de crypto de l'année, s'il est positif et si les cessions dépassent 305 € | 2042-C (2025), p. 3 ; 2086 (2025), p. 5 et 7 ; brochure p. 148 |
| **3BN** (2042-C) | Cession d'actifs numériques, report de la 2086 : moins-value | La perte, dans les mêmes conditions | idem |

**2086**, une colonne par cession, au nom du déclarant 1 (formulaire N° 16043*07, 2025) :

| Ligne | Libellé officiel | Ce que Vigie y met | Source (page) |
|---|---|---|---|
| 211 | Date de la cession | Date de la vente | p. 1 |
| 212 | Valeur globale du portefeuille au moment de la cession | Valeur de toutes les cryptos Trade Republic juste avant la vente | p. 1 et 6 |
| 213 | Prix de cession | Prix de vente avant frais | p. 1 et 6 |
| 214 | Frais de cession | Frais de la vente | p. 1 et 6 |
| 215 | Prix de cession net des frais | 213 − 214 | p. 1 |
| 216 | Soulte reçue ou versée lors de la cession | 0 | p. 1 |
| 217 | Prix de cession net des soultes | = 213 | p. 1 |
| 218 | Prix de cession net des frais et soultes | = 215 | p. 1 |
| 220 | Prix total d'acquisition | Tous les achats de crypto avant la vente | p. 2 et 7 |
| 221 | Fractions de capital initial contenues dans le prix total d'acquisition | Parts déjà imputées par les ventes précédentes (toutes années) | p. 2 et 7 |
| 222 | Soultes reçues en cas d'échanges antérieurs | 0 | p. 2 |
| 223 | Prix total d'acquisition net | 220 − 221 − 222 | p. 2 |
| (sans numéro) | Plus-values et moins-values : l. 218 − [l. 223 × (l. 217 / l. 212)] | Résultat de la cession | p. 2 |
| 224 | Plus-value ou moins-value globale du déclarant 1 | Somme des résultats | p. 2 |
| 51 | Total des prix de cession au niveau du foyer fiscal | Somme des lignes 218 | p. 5 et 7 |
| 52 | Total des plus-values et moins-values du foyer | = 224, à reporter en 3AN ou 3BN | p. 5 et 7 |

Cessions de 305 € au plus : la 2086 reste à joindre (brochure p. 148) ; Vigie montre alors les lignes 211 à 218 et 51 seulement.

**2074** (N° 11905*26, 2025), affiché seulement si des moins-values antérieures sont imputées :

| Ligne | Libellé officiel | Ce que Vigie y met | Source (page) |
|---|---|---|---|
| Cadre 10 | Montant de vos moins-values antérieures reportables sur 10 ans : situation au 31.12.2024 | Reste de chaque année d'origine à la fin de l'année précédente | 2074 p. 5 ; notice 2074-NOT p. 15 |
| 1164 | Total des moins-values antérieures imputées | Moins-values antérieures imputées dans l'année | 2074 p. 14 ; notice p. 16 |
| Cadre 12 | Suivi de vos moins-values antérieures reportables : situation au 31.12.2025 | Reste de chaque année d'origine à la fin de l'année | 2074 p. 6 ; notice p. 16 |

La notice dit qu'on peut être dispensé de la 2074 quand les banques ont calculé toutes les plus-values ; le détail va alors sur papier libre ou sur la fiche 2074-CMV (notice p. 4 et 5). Phrase proposée sous le tableau : « Si tu es dispensé de la 2074, ces montants se reportent sur la fiche 2074-CMV. »

**3916 / 3916-bis** (N° 11916, formulaire 2026) : cadre 3 pour un compte bancaire, cadre 4 pour un compte d'actifs numériques (p. 2) ; sont concernés les comptes ouverts, détenus, utilisés ou clos à l'étranger dans l'année (p. 5). Vigie n'affiche que le rappel du § 5.9 d, sans montant. La 2042 (p. 4) demande aussi de cocher la case **8UU** « Comptes ouverts, détenus, utilisés ou clos à l'étranger ».

### Retenues : ce que disent les opérations (2AB, 2CK, 2BH)

- Dans la base de test, seuls `DIVIDEND` et `INTEREST_PAYMENT` ont un impôt (colonne `tax`). `BUY` et `SELL`, crypto comprise, n'en ont pas, et aucun type d'opération ne représente un acompte ou des prélèvements sociaux.
- `tax` est **un seul montant** : le fichier ne dit ni sa nature (retenue étrangère, acompte de 12,8 %, prélèvements sociaux) ni qui l'a prélevé. Les montants de test sont fictifs et ne prouvent rien sur les taux.
- L'aide de Trade Republic (vue seulement dans les résumés d'un moteur de recherche, ses pages n'ont pas pu être ouvertes) indique que, pour un résident français, elle retient l'impôt sur les dividendes et les intérêts, et fournit un IFU pour les comptes de sa succursale française. Non vérifié.
- D'où la proposition : aucun montant en 2AB, 2CK, 2BH. Vigie affiche à part « Impôts retenus sur tes dividendes du CTO et tes intérêts : X (nature non précisée par Trade Republic) ».
- 2BH attend le montant des **revenus** déjà soumis aux prélèvements sociaux, et non les prélèvements payés comme le § 5.9 d le laisse entendre.

### Ce qui a été décidé

1. Les cases et lignes ci-dessus sont validées.
2. 2AB, 2CK, 2BH sans montant.
3. **Frais d'une vente de crypto.** La notice 2086 (p. 6 et 7) calcule le quotient avec le prix **avant** frais, et ne retire les frais que du premier terme. `tax.rs` utilisait partout le prix net (§ 6.2 de `PLAN-2.md`) : corrigé selon la notice. La simulation reste sans frais.
4. **Autres années que 2025.** Le tableau est affiché pour toute année terminée, avec « Cases relevées dans les notices des revenus 2025 : vérifie-les pour une autre année. »
5. « et coche la case 8UU de la 2042 » est ajouté au rappel sur le 3916.

### Limites à connaître

- Dividendes étrangers : la brochure (p. 125) demande le brut « majoré du crédit d'impôt conventionnel ». Vigie additionne le net et tout l'impôt retenu, ce qui peut être différent. La brochure renvoie à la 2047 quand l'établissement payeur est à l'étranger (p. 121 et 134) : formulaire hors du plan, non relevé.
- Des distributions de fonds peuvent relever de 2TS et non de 2DC : Vigie ne sait pas les distinguer.
- Un retrait d'un PEA de moins de 5 ans (case 3VT) n'est pas couvert : Vigie ne suit pas les retraits.
- La 2086 demande la valeur de **toutes** tes cryptos, où qu'elles soient, au moment de la vente : Vigie n'a que celles de Trade Republic, au cours de clôture du jour pour les autres titres que celui vendu.
- Les montants sont affichés au centime, comme le reste de la Fiscalité.

Formulaires et notices lus : [2042](https://www.impots.gouv.fr/sites/default/files/formulaires/2042/2026/2042_5535.pdf), [2042-C](https://www.impots.gouv.fr/www2/fichiers/documentation/brochure/ir_2026/pdf_som/2042-C.pdf), [2074](https://www.impots.gouv.fr/sites/default/files/formulaires/2074/2026/2074_5497.pdf), [2074-NOT](https://www.impots.gouv.fr/sites/default/files/formulaires/2074/2026/2074_5500.pdf), [2086](https://www.impots.gouv.fr/sites/default/files/formulaires/2086/2026/2086_5515.pdf), [3916](https://www.impots.gouv.fr/sites/default/files/formulaires/3916/2026/3916_5454.pdf), brochure [capitaux mobiliers](https://www.impots.gouv.fr/www2/fichiers/documentation/brochure/ir_2026/pdf_som/08-RCM_121a136.pdf) et [plus-values](https://www.impots.gouv.fr/www2/fichiers/documentation/brochure/ir_2026/pdf_som/09-plus_values_137a156.pdf).

## Idées

- Chercher pourquoi la mémoire après 10 minutes est passée de 174 à 187 Mo (0.1.0) à plus de 220 Mo.
- Empêcher une deuxième Vigie : fenêtre cachée, un lancement depuis le raccourci en ouvre une seconde (il faudrait la dépendance « single instance » de Tauri, que le plan exclut).
- « Ce que ça coûte » : compter aussi les taxes payées à l'achat (taxe sur les transactions financières) ; le § 5.8 ne retient que les impôts des dividendes et des intérêts.
- Fiscalité : une somme vide peut s'afficher « −0 € » (par exemple « cessions −0,00 € » sans cession de crypto dans l'année, ou la valeur d'un PEA vide).
- Rapport PDF du Bilan : ses tableaux gardent la marge que l'application donne aux tableaux et dépassent sans doute de 16 px à droite (corrigé pour le rapport de la Fiscalité seulement).

## Bilan en dashboards (demande du 2026-12-07)

Fait : en haut du Bilan, « Page » (l'écran d'avant, inchangé) ou « Dashboard ». Quatre modèles et des dashboards à créer, nommer, renommer et supprimer. Chaque tuile se remplit, se redimensionne, se déplace et se retire. Le choix et les dispositions sont enregistrés (`ui.bilanMode`, `ui.dashboards`).

Vérifié dans un navigateur avec de fausses données, pas dans la fenêtre de Vigie : modèles, création, renommage, suppression, ajout, taille, déplacement, retour après rechargement, mode discret, thème clair, largeur de 1200 px.

À voir dans l'application :

- les chiffres des tuiles face à ceux de la page ;
- déplacer et redimensionner une tuile à la souris ;
- la fluidité quand les cours arrivent (marché ouvert).

Limites :

- les tuiles ne reprennent pas tout le détail de la page : phrases sur les corrélations, concentration, dates de la pire baisse, phrases de « Ce que ça coûte », contribution de chaque titre au gain de l'année ;
- pas d'export PDF d'un dashboard (celui de la page reste).

## Fiscalité en dashboards (demande du 2026-12-07)

Fait : même choix « Page » ou « Dashboard » en haut de la Fiscalité. Trois modèles (L'essentiel, Ma déclaration, Avant de vendre), des dashboards à soi, 22 contenus de tuile. L'année, les exports PDF et CSV, l'alerte des moins-values qui expirent et l'avertissement « estimation » restent au-dessus des tuiles. « Simuler une vente » est le bloc de la page, déplacé dans sa tuile. Enregistré dans `ui.fiscMode` et `ui.fiscDashboards`. La grille est maintenant commune au Bilan et à la Fiscalité (`dashboardGrid.ts`).

Vérifié dans un navigateur avec de fausses données, pas dans la fenêtre de Vigie : les trois modèles, création d'un dashboard, simulateur dans la tuile puis de retour dans la page, taux et PFU ou barème, rechargement, mode discret, thème sombre, largeur de 1100 px ; le dashboard du Bilan après la mise en commun.

À voir dans l'application :

- les chiffres des tuiles face à ceux de la page, surtout « Ma déclaration » avec un formulaire 2086 ou 2074 ;
- les exports PDF et CSV depuis le dashboard ;
- changer un réglage (taux, PEA) dans une tuile, puis le retrouver sur la page.

Limites : les tuiles ne reprennent pas les phrases de méthode de la page ; le tableau des ventes ne montre pas le prix moyen pondéré ni le prix de revient (ils restent sur la page et dans les exports).

## Grand graphique : unités seules (demande du 2026-12-07)

Fait : les boutons de période (1J à Max) sont retirés, car chacun changeait aussi l'unité et donc le sens des indicateurs (la « MM 200 » devenait une moyenne à 200 semaines). Restent les unités, avec « Mois » en plus (bougies calculées à partir des bougies jour). Un graphique s'ouvre sur ses 180 dernières bougies ; la molette atteint le reste, et le plein écran garde ce qui était affiché. La ligne « Historique disponible : N jours » est retirée.

Vérifié par les tests et dans un navigateur avec de fausses données, pas dans la fenêtre de Vigie.

À voir dans l'application :

- « Mois » avec un titre réel, ses résultats et une comparaison ;
- 180 bougies à l'ouverture : trop ou trop peu ?

## Lot 47

- Droits Yahoo : aucune autorisation d'archivage. L'historique des attentes reçues de Yahoo sera un réglage **désactivé par défaut**. À toi de décider de l'activer.
- Essai comparatif des fournisseurs à clé (FMP, Alpha Vantage) non fait : il demande de créer des comptes.
- Chemins de collecte : `market/fundamentals.rs` (`update_fundamentals`), appelé par la synchronisation, la fiche, le graphique et l'outil de Claude.

## Lot 48

- Base en version 5. Tests : migration depuis la version 4, réouverture, échec sans changement de version, refus d'une base plus récente, mémoire conservée après redémarrage.
- Ajout par rapport au plan : une table `guidance_observations` pour les perspectives (plusieurs par publication).
- À voir avec le compte réel : la mise à niveau de ta base (faire la copie de `docs/calculs-etape5.md` avant).

## Lot 49

- Tous les exemples chiffrés passent (BPA +10 %, CA −2 %, perte, attendu nul, devise différente, −4 points face à l'indice).
- Choix : sans base comptable précisée, deux sources différentes ne sont pas comparées.
- Le graphique et l'outil de Claude reprennent les chiffres du dossier. Claude ne reçoit pas les chiffres saisis ou importés.
- Comparateurs : `^GSPC`, `^FCHI`, `^STOXX50E`, demandés à Yahoo seulement quand le dossier d'un titre est ouvert.

## Lot 50

- Section « Attentes et résultats » dans la fiche d'une action ; la bulle E (infobulle épinglée), l'agenda du Bilan et « Pourquoi ? » y mènent.
- Vue dans un navigateur avec de fausses données, pas dans la vraie fenêtre. À voir avec un vrai titre : la section, la bulle E, « Pourquoi ? ».
- « Les conserver » active l'historique des réponses Yahoo (désactivé par défaut).
- Fondamentaux : évolution sur un an et flux de trésorerie saisi ; les marges s'affichent quand elles sont saisies. Rien n'est calculé à partir d'EDGAR.

## Lot 51

- Moteur des scénarios : l'exemple à 100, 140 et 120 passe sans réseau.
- Détection d'une division : seulement pour un cours de référence repris de la cotation (seuil 20 %).

## Lot 52

- « Scénarios · mes hypothèses » dans la fiche, vu dans un navigateur avec un faux cœur : exemple, versions, mode discret.
- À essayer dans la vraie fenêtre : saisie, curseurs, « Enregistrer une nouvelle version », reprise d'une version, effacement.
- En mode discret, toute la section est masquée (cibles, probabilités, résultats).

## Lot 53

- Adaptateurs Trésor et BCE, historique avec révisions, gestion des échecs ; tests sur réponses fictives (pente témoin 72 pb, fréquences distinctes).
- Les trois requêtes ont été rejouées à la main le 14/12/2026 ; l'application elle-même ne les a pas encore lancées (à faire à la première activation).

## Lot 54

- Nouvelle vue « Radar » (Ctrl 6, palette) : le plan la nomme « Marchés », nom déjà pris par la première vue.
- Sections repliables, courbe US, tuiles avec mini-courbes, calendrier avec import CSV/ICS et liens officiels ; tuile facultative « Repères de marché » au tableau de bord (la disposition enregistrée ne change pas).
- Refus, annulation et changements d'heure décalés : couverts par les tests. Vue dans un navigateur avec de fausses données.
- À voir dans la vraie fenêtre : activation d'un flux (premier vrai appel), import d'un fichier ICS réel (BLS téléchargé à la main, Eurostat).
- Le filtre « Mes entreprises » reprend l'agenda (titres détenus et suivis).

## Lot 55

- Sensibilité testée sur séries synthétiques ; bouton dans Radar → Taux. À voir avec le vrai historique.
- VIX, crédit, Brent, or, taux nationaux quotidiens : aucun adaptateur activé, décision notée dans sources-etape5.md. Aucune clé demandée.

## Lot 56

- Bilan → « Et si ? » sous le risque : choc par ligne, société, secteur, classe ou tout, liquidités saisies (Vigie ne connaît pas le solde). Les six cas fictifs du plan passent en test ; aucune écriture sur les positions ni les alertes.
- En mode détaillé seulement (pas de tuile de tableau de bord).

## Lot 57

- Import CSV d'une composition avec aperçu, fichier refusé en entier à la moindre erreur ; direct, via chaque fonds, total et part non ventilée ; 15,3 % reproduit ; panier de garantie et fonds à swap sans exposition inventée.
- Sans composition importée, les secteurs viennent de Yahoo (marqués « estimés ») et les sociétés restent inconnues.
- Correction locale d'un regroupement : par la colonne `issuer_id` du fichier réimporté (chaque import reste daté). Pas d'éditeur ligne à ligne.
- Un fonds est reconnu « à swap » par son nom (« swap », « synth ») : à vérifier sur les fonds détenus ; sinon importer la composition avec « panier de garantie ».

## Lot 58

- Priorités et conflits du § 5.5 C, change composé sur les lignes cochées ; somme des contributions égale au résultat avant arrondi.

## Lot 59

- Relecture 2008, 2020, 2022 ou dates libres ; couverture, exclusions motivées, performance vécue à part. « Charger l'historique des cours » interroge les places (seul appel réseau).
- Pas d'indice de substitution (optionnel dans le plan).
- À voir avec de vrais titres : profondeur réelle des cours de chaque place et des paires `EURxxx=X`.

## Lot 60 (0.8.0)

Vérifié :
- Mise à niveau 0.7.3 → 0.8.0 sur une base v4 **fictive** : migration v5, seconde ouverture, alerte, préférence, document de marché et analyse gardés, intégrité et clés étrangères. La base réelle n'a pas été touchée.
- `fmt`, `clippy`, tests, `tsc`, `npm run build`, construction Windows.
- Écrans vus dans un navigateur avec des **données simulées** : attentes, scénarios, Radar, « Et si ? », mode discret.

Données réelles testées : seulement les trois flux publics (Trésor, BCE), rejoués à la main le 2026-12-14.

**Pas fait** : installeur ni installé ni lancé ; rien vu dans la vraie fenêtre ; aucune donnée du compte ; thème clair, zoom 125/150 %, petit écran, deux fenêtres à revoir à la main.

Extensions indisponibles : VIX, crédit, Brent, or (liens), substitut d'indice à la relecture, solde de liquidités.

Avant d'installer par-dessus une base réelle, copier `%APPDATA%\mon-suivi\mon-suivi.db` (Vigie fermée) : une version antérieure n'ouvrira plus la base migrée.

## Lot 61

- Fiche → « Ma conviction » : quatre questions, critères (mesurés ou non), brouillon, validation, révision avec motif, revues personnelles, effacement. « Depuis ta dernière revue » est aussi dans « Pourquoi ? ».
- Recette en test : deux révisions, résultat corrigé, critère sans source, version connue à une date passée, effacement en cascade. Migration v5 → v6 et annulation sur contrainte testées sur bases fictives.
- Vu avec des données simulées ; à essayer avec un vrai titre.
- Le critère mesuré prend la dernière valeur connue de chaque période, sans distinguer les bases comptables (publiée ou ajustée).

## Lot 62

- Miroir → « Tes cycles clôturés » (seuil de cinq cycles). Les trois cas numériques, deux comptes, vente partielle, titres reçus et cycle ouvert passent en test.
- Frais compris, retenue fiscale ajoutée au produit des ventes et aux dividendes.
- Un cycle avec des titres reçus sans paiement est exclu, même si c'est une division : le fichier ne permet pas de les distinguer.
- À vérifier avec le compte réel : le nombre de cycles exclus pour « quantité détenue » (une opération que Vigie ne lit pas, division par exemple).

## Lot 63

- Miroir → « Tes décisions face à une référence » : sur demande seulement (la référence demande ses cours, comme au Bilan).
- Testé : un apport ne crée pas de performance ; une vente puis un rachat n'ajoutent rien à la référence ; horizons non échus laissés ouverts ; conviction comptée seulement si validée avant l'achat.
- Choix à confirmer : un achat payé par une vente ou un dividende du même compte n'est pas un nouvel apport. Les retraits ne sont pas visibles dans le fichier de Trade Republic d'une façon fiable (le compte espèces paie aussi la carte) : l'argent sorti reste compté des deux côtés.
- Cours Trade Republic après une division : le prix d'achat d'origine n'est pas retraité, comme dans les mesures déjà en place.

## Lot 64

- Fiche → « Qu'est-ce que je pourrais avoir mal compris ? » (aussi proposé dans « Demander à Claude ») : dossier consultable, envoi seulement sur demande, avec le même consentement que les autres demandes. Rien n'est gardé.
- Testé avec une réponse simulée : aucun texte de conviction ni position ne part, un titre de presse hostile ne ferme pas le bloc de données, les références inventées sont retirées, les « probabilités » chiffrées aussi.
- Sans recherche web : tout ce qui est cité doit être une ligne du dossier.
- « Ne pas attendre la réponse » ignore le résultat ; la demande déjà partie n'est pas interrompue (et reste facturée).
- **Pas essayé avec le vrai Claude** (ni clé ni abonnement utilisés pendant la construction) : à faire sur un titre, en lisant d'abord le dossier.
- La consigne demande de ne rien conseiller ; aucun filtre automatique ne le garantit.

## Lot 65

- Tuile « Depuis ta dernière visite » : Bilan → Dashboard → « Ajouter une tuile ». Elle n'est dans aucun modèle. La synthèse est dans la tuile elle-même (pas de fenêtre à part).
- Ordre fixe : critère contredit, publication, exposition, macro, échéance (7 jours). Cinq au plus ; les suivants viennent après « Marquer comme lu ». La date de dernière lecture n'avance que quand plus rien n'attend.
- Premier passage : les trente derniers jours.
- Seuils choisis, à confirmer : 0,25 point sur un taux à 10 ans, 2 % sur l'euro-dollar.
- « Exposition modifiée » = des achats ou des ventes, ou une composition de fonds importée. Une variation de poids due aux seuls cours n'est pas signalée.
- « Publication » = des résultats présents dans Vigie (saisis, importés ou relevés) pour les titres détenus ou suivis : une publication que Vigie n'a pas n'apparaît pas.
- Les cinq horizons sont des raccourcis vers les vues existantes, pas cinq synthèses distinctes.
- Mode discret : tes critères, tes revues, tes scénarios sont masqués ; l'activité d'achat et de vente aussi.

## Lot 66 (0.9.0)

Vérifié :
- Mises à niveau v4 → v6 et v5 → v6 sur des bases **fictives** (alerte, préférence, document de marché, analyse, scénarios gardés ; annulation sur contrainte ; refus d'une base plus récente).
- Confidentialité : la seule demande nouvelle à Claude (« Mal compris ? ») est simulée et contrôlée : aucun texte de conviction ni position. Les chiffres saisis comme personnels ne partent pas non plus. Aucun export, notification ou prompt existant ne lit les nouvelles tables. Vigie n'a pas d'export de diagnostic.
- `fmt`, `clippy`, tests, `tsc`, `npm run build`, construction Windows, mesures.

**Pas fait** : installeur ni installé ni lancé ; recette de `publier.md` à faire avant de publier ; rien vu dans la vraie fenêtre ; aucune donnée du compte ; Claude réel non essayé pour la contre-analyse.

Revenir en arrière : avant d'installer, fermer Vigie et copier `%APPDATA%\mon-suivi\mon-suivi.db` (avec `-wal` et `-shm` s'ils existent). Pour revenir à 0.7.3 ou 0.8.0 : fermer Vigie, réinstaller l'ancienne version, remettre la copie à sa place.

## Après le premier essai (2026-12-14)

- « Et si ? » et « Qu'est-ce que je pourrais avoir mal compris ? » sont retirés (lots 58 à 60 et 64) : les passages ci-dessus qui les décrivent ne s'appliquent plus.

- Le Radar est retiré (lots 55 à 57) ; les passages ci-dessus et les § 4 des sources ne décrivent plus l'application. « Le dollar, sur un an » est à comparer avec un vrai portefeuille.

- Les passages ci-dessus sur les scénarios saisis (lots 50 et 51), « Ma conviction » (lot 61) et le groupe « achats précédés d'une conviction » ne s'appliquent plus.
- « Dans 12 mois » : à comparer sur quelques vrais titres (actions, fonds, crypto), en particulier après une division d'actions.

## Étape 7 — Lot 81 : état initial et photographie

Point de départ : `main` propre, Vigie 0.10.0, SQLite v8, 383 tests passent (5 ignorés), `cargo test` 42 s en partant d'un état compilé à froid.

À regarder :
- Rien ne change dans l'application : le lot ne fait que déplacer du code (fonctions internes `…_at`) et ajouter la photographie. Relire le diff de `src/commands.rs` et de `src/views/` : aucune ligne de calcul n'a changé, seules des signatures (base, cours, date, heure en paramètres).
- La photographie : `cargo test photographie`. Elle ouvre `tests/photographie/base_v8.sql` (99 réponses comparées à `tests/photographie/attendu/`, 1,3 Mo). `VIGIE_PHOTO=enregistrer` ne sert qu'à une différence voulue, dans un commit séparé.

Lectures à remplacer ou à suivre pendant l'étape (relevées au début du lot, lignes de la fin du lot 81) :
- `tr_type` : `db/repo.rs` 322-334 (`history`), 448 (`isins_held_since`), 469-476 (`transactions_upsert`), 605-616 (`movements`), 1323-1327 et 1355-1359 (`transactions_filtered`), 1381 (`charges`), 1405 (`gifts`), 1437-1439 et 1468 (`tax_operations`) ; `domain/tax.rs` 19-21 (constantes `INTEREST`, `PEA_DEPOSIT`), 56 (champ de `Op`), 315, 449, 869, 940, 1143 ; `domain/declaration.rs` 364 ; `domain/classify.rs` 28-29 ; `tr/export.rs` 28, 129, 174-182, 216. Tests seulement : `ai/context.rs` 430-436, `ai/tools.rs` 660-670, `alerts/tests.rs` 280, `views/bilan.rs` 1062-1068, `views/bilan_mesures.rs` 92, `views/briefing.rs` 238, `views/fiche.rs` 1140-1146, `views/fiscalite.rs` 750-756, `views/miroir.rs` 295-301.
- `tr_positions` : `db/repo.rs` 82, 88, 100, 436, 446 ; `db/mod.rs` 292 (liste des tables d'un test).
- `Account::from_kind` : `domain/tax.rs` 38 (définition, `_ => Crypto`), `db/repo.rs` 1459, `views/bilan.rs` 502.

Décisions prises seul :
- La photographie est un test de l'intérieur du crate (`src/photographie.rs`) et non un test d'intégration de `tests/` : les fonctions internes `pub(crate)` qu'elle appelle ne sont pas visibles d'un test d'intégration. Les fichiers restent sous `src-tauri/tests/photographie/`, comme le plan l'écrit.
- Extractions (§ 7.1 b) : `portfolio_summary_at`, `position_detail_at`, `watchlist_items` (`commands.rs`) ; `bilan_at`, `benchmark_at`, `stress_positions_at` (`views/bilan.rs`) ; `exposure_view` (`views/stress.rs`) ; `dollar_from` et `american` rendues visibles (`views/dollar.rs`) ; `mirror_at`, `compare_at` ; `fees_at` ; `projection_at`, `past_rates_at` ; `target_at` ; `fiscalite::screen`, `briefing::read` et `sync::quantity_gaps` rendues visibles. Les parties qui lisent les bougies d'un indice en cache (`benchmark_curve`, `mirror_compare`, `dollar_effect`, `past_rates`) reçoivent désormais les bougies en paramètre ; la commande les lit comme avant, la photographie les lit dans la base figée. Dans `past_rates`, la lecture des bougies se fait avant le contrôle du périmètre, sans effet visible.
- Parties non photographiées parce qu'elles passent par le réseau : le rafraîchissement des indices et la liste Trade Republic de `day_curve`. La courbe du jour est photographiée à partir de `day_points` avec des cours de la journée fixes (`day_history` dans le test).
- `stress_positions` n'est pas sérialisable : sa photographie est la sortie de débogage `{:#?}` (`bilan-positions-simulation-*.txt`). `exposure_get` est photographiée en JSON.
- Le titre américain de la base figée a l'ISIN `US0000000002` et non `XX…` : l'effet du dollar ne reconnaît un titre américain qu'à ce préfixe. Fictif quand même.
- Deux virements reçus (`TRANSFER_INBOUND`, `TRANSFER_INSTANT_INBOUND`) sont aussi placés sur le PEA : sans eux, l'erreur volontaire n° 2 ne changerait rien (le filtre de `tax.rs` exige déjà le compte PEA).
- `FREE_RECEIPT` a `kind = 'BUY'` en base (c'est ce que `classify` lui donne) ; les types de trésorerie ont `kind = 'IGNORE'`.
- Mesures du § 7.2 : nouveau test `mesures_etape7` (`views/bilan_mesures.rs`), voir `mesures.md`. Il garde le jeu en v8 pour mesurer la migration au lot 82.

Preuve que le filet attrape (§ 7.1 d), les trois essais faits puis annulés :
1. retirer le `TRANSFER_IN` du 2026-03-02 du PEA dans `base_v8.sql` : 6 fichiers diffèrent (`fiscalite-calcul-2024.json` : versements 11 500 → 10 000) ;
2. faire compter `TRANSFER_INBOUND` comme versement du PEA dans `domain/tax.rs` : 6 fichiers diffèrent (versements 11 500 → 12 200) ;
3. changer la valeur de `tax::INTEREST` : 10 fichiers diffèrent (`bilan-ALL-2025.json`, impôt estimé).
La photographie rejouée trois fois de suite après l'enregistrement est identique, sans réseau.

## Étape 7 — Lot 82 : migration v9

À regarder :
- Rien de visible. `cargo test` : 391 tests passent, dont la photographie du lot 81, **identique** après la migration (la base figée en v8 est migrée en v9 avant chaque comparaison).
- `db/migrate_v9.sql` : table `connections` (une ligne `tr`), colonnes de `accounts` (`connection_id`, `external_id`, `family`, `currency`), `transactions.tr_type` renommée `broker_type` avec `flow` et `connection_id`, `tr_positions` renommée `broker_positions`, table `instrument_aliases`, `app_errors` sans `CHECK` sur la source.
- Les valeurs de `flow` sont recopiées dans `docs/connecteurs.md`.

Décisions prises seul :
- **`connection_id` sans `REFERENCES`.** SQLite refuse `ADD COLUMN … NOT NULL DEFAULT 'tr' REFERENCES connections(id)` quand les clés étrangères sont actives (la colonne ajoutée avec `REFERENCES` doit avoir `NULL` pour défaut). Le plan écrit pourtant `REFERENCES connections(id)`. Les colonnes `accounts.connection_id`, `transactions.connection_id` et `broker_positions.connection_id` sont donc de simples textes ; le lien est vérifié par un test (`upgrades_the_frozen_version_8_base_and_opens_it_again`) et le sera par le code des lots 83 à 85. Voir `blocages.md`.
- `connections.created_at` reçoit l'heure de la migration ; `last_sync_at` et `data_as_of` reçoivent la date de la dernière lecture des positions (`MAX(synced_at)`), ou rien sur une base vierge.
- `GIFT` et `REFERRAL` partagent `BONUS` : aucun calcul ne les distingue, ils sont tous deux ignorés.
- `instrument_aliases` est remplie par `INSERT OR IGNORE` : si deux cryptos portent le même symbole, la première par ISIN garde le code.
- `domain/classify.rs` reçoit `Flow` et `flow_of`, pour que les lignes écrites après la migration reçoivent leur `flow` (`repo::transactions_upsert`). Le lot 84 les déplace dans `broker/trade_republic.rs`.
- SQL de `db/repo.rs` : seuls les noms de colonne et de table changent. Les champs Rust `tr_type` ne sont pas renommés avant le lot 86.
- `Db::open` d'une base de version 10 est refusé (test `refuses_a_version_10_base`).

## Étape 7 — Lot 83 : contrat et catalogue

À regarder :
- Rien de visible. `broker/` (contrat, types normalisés, catalogue de Trade Republic seul), `db/connections.rs`, commande `connections_list()` (déclarée, non appelée par l'écran). Le contrat et la règle des secrets sont dans `docs/connecteurs.md`.
- 400 tests passent ; photographie identique.

Décisions prises seul :
- `Connector` est, à ce lot, une énumération sans contenu (`TradeRepublic`) qui ne sait que dire ses capacités et son code. Les fonctions `accounts`, `positions` et `operations` et la session qu'elle porte arrivent au lot 84 avec `broker/trade_republic.rs` (le plan crée ce fichier au lot 84).
- Les droits « document fiscal » de Trade Republic sont à `non` : Vigie ne lit aucun relevé fiscal de Trade Republic. La couleur du catalogue (`#2b2b2b`) est neutre, à remplacer par celle de l'écran Connexions.
- Source d'erreur inconnue : au lieu d'un échec silencieux du `CHECK` d'avant, elle est écrite sous `APP` (voir `docs/connecteurs.md`). Ce cas n'arrivait pas dans le code existant.
- `secrets.rs` : seules des visibilités changent (`pub(crate)`), pour le test de la règle.
- `connections_list()` laisse de côté une connexion dont le courtier est inconnu du catalogue (écrite par une version plus récente).

## Étape 7 — Lot 84 : connecteur Trade Republic

À regarder :
- Rien de visible. `broker/trade_republic.rs` enveloppe `account_pairs`, `compact_portfolio_by_type` et l'export officiel, et rend les types normalisés (`BrokerAccount`, `Holdings`, `BrokerOperation`). `sync.rs` ne parle plus du vocabulaire de Trade Republic pour les comptes, les positions et les opérations : il appelle `Access::accounts`, `positions` et `operations`.
- `domain/classify.rs` ne contient plus que `Kind` et `Flow`. `classify`, `flow_of`, `FREE_RECEIPT` et le compte `CRYPTO` vivent dans `broker/trade_republic.rs`.
- Preuve de l'identité des lignes : `tests/photographie/export-csv-attendu.txt` contient les lignes que l'ancien code (fin du lot 83) écrivait en base à partir de `docs/tr-samples/export.csv` ; le test `the_sample_writes_the_rows_it_wrote_before_the_connector` rejoue l'échantillon à travers le connecteur et compare octet par octet. Essai volontaire : `TRANSFER_INSTANT_INBOUND` placé en `PEA_DEPOSIT` dans `flow_of` fait échouer ce test (annulé).
- 406 tests passent ; photographie identique ; clippy et `cargo fmt --check` propres.

Décisions prises seul :
- **`Connector` reste sans contenu**, et un second type `Access<'a>` porte les liens ouverts (`channel`, `session`). Le plan parlait d'une variante qui porte la session ; mais `Connector` doit rester `Copy` et utilisable sans connexion (catalogue, capacités, écran Connexions). Le `match` sur la variante est à un seul endroit (`Access`), ce qui garde l'esprit de D2.
- `tr::export` ne garde que `download`. La lecture du fichier (`parse_csv`) est dans le connecteur, car elle traduit les types de Trade Republic ; le type `Operation` disparaît au profit de `BrokerOperation` (écrit par `repo::transactions_upsert`, qui écrit désormais `flow` tel que le connecteur le donne).
- Le rapprochement des cryptos passe par `instrument_aliases` (`repo::isin_by_alias`), au lieu de `instruments.tr_symbol`. `instrument_save` écrit l'alias d'une crypto qui a un symbole ; sans cela une crypto ajoutée après la migration ne serait pas retrouvée. `tr_symbol` reste lue par le résolveur de sources (lot 86).
- Une ligne du fichier qui ne donne qu'un code (une crypto) devient un `InstrumentRef` sans nom et de nature `Other` (ou `Crypto` sur le compte crypto) : le fichier ne dit rien de plus.
- `positions` d'un compte crypto rend une lecture vide : Trade Republic range les cryptos dans le portefeuille du CTO, et cette lecture remplace aussi le compte `CRYPTO` (`Holdings::covers`). Le moteur ne le sait plus.
- Hors périmètre : les champs `tr_type` des fonctions de calcul et les `FREE_RECEIPT` des requêtes SQL de `db/repo.rs` restent (lot 86).

## Étape 7 — Lot 85 : synchronisation par connexion

À regarder :
- Rien de visible. `sync.rs` est découpé en `sync/mod.rs` (planification, `PriceBoard`, événements, alertes), `sync/broker.rs` (comptes, positions, opérations et contrôle des quantités d'une connexion, à travers le connecteur) et `sync/market.rs` (fiches, détails des fonds, places, fondamentaux, clôtures, suivi des cours). `sync/broker.rs` n'importe plus rien de `crate::tr`.
- `state.rs` : un registre `Connections` tient les connexions vivantes par identifiant (une seule, `tr`). `follow_connection`, le canal, l'historique et la reprise de session font ce qu'ils faisaient.
- Une synchronisation écrit `connections.last_sync_at` et `data_as_of` : après la lecture des positions d'un compte, et après l'écriture des opérations. Test : `a_replayed_export_writes_its_operations_and_stamps_the_connection`.
- Les tests de `sync.rs` (écarts de quantité, délai de grâce de 2 h, cours publiés, fiches jamais gardées) sont repris tels quels à leur nouvel emplacement. 412 tests passent, la photographie est identique, clippy et `cargo fmt --check` sont propres.

Décisions prises seul :
- **La liste de surveillance reste dans `sync/market.rs`.** Le contrat du lot 83 (comptes, positions, opérations) ne la contient pas ; elle appelle donc encore `tr::topics`. Elle n'est lue que si les capacités du connecteur disent `watchlist`, c'est le travail du lot 87.
- **Une écriture par lecture, pas une transaction par connexion.** Le plan écrit « une transaction par connexion » ; le code écrit comme avant : une transaction pour les comptes remplacés par une lecture de positions, une pour les opérations. Chaque écriture marque aussi la connexion, dans le même appel à la base. Regrouper toute une synchronisation en une transaction ferait attendre toute lecture réseau avant d'écrire, ce qui change ce que voit l'écran pendant une synchronisation lente.
- `Context` reçoit l'identifiant de la connexion et son `Connector`. `link()` fait un `match` exhaustif sur le connecteur : ajouter un courtier fait échouer la compilation à cet endroit. La source des erreurs d'un courtier vient du catalogue (`error_source`) et non plus d'un texte écrit en dur.
- Les colonnes `connection_id` des tables écrites gardent leur valeur par défaut (`tr`) : aucune écriture ne la fixe encore, puisqu'il n'y a qu'une connexion. Le premier second connecteur devra la passer à `transactions_upsert`, `account_upsert` et `positions_replace` (le plan d'IG).
- `quantity_gaps` n'est plus exportée que pour les tests (la photographie).

## Étape 7 — Lot 86 : calculs sans vocabulaire de Trade Republic

À regarder :
- Rien de visible. Aucune lecture de calcul ne nomme plus un type de Trade Republic : les requêtes de `db/repo.rs` lisent `flow` (`SHARES_IN` pour les parts reçues sans paiement, `INTEREST` pour les intérêts), `domain/tax.rs` lit `Op.flow` (`Flow::Interest`, `Flow::PeaDeposit`) et les constantes `tax::INTEREST` et `tax::PEA_DEPOSIT` n'existent plus. L'outil `INTEREST` de Claude lit `flow = 'INTEREST'`.
- Toutes les requêtes de calcul filtrent `accounts.family = 'CASH'` : positions détenues, mouvements, historique d'un titre, frais et retenues, cadeaux, estimation fiscale, opérations vues par Claude, frais payés (écran Frais) et alerte « opérations récentes » du briefing. Le test `a_leveraged_account_is_read_by_no_calculation` pose un compte à effet de levier garni de toutes sortes d'opérations et vérifie qu'aucune lecture ne le voit.
- `Account::from_kind` prend un `AccountKind` et nomme chaque cas, sans cas par défaut : un nouveau type de compte ne compile pas tant qu'on ne l'a pas placé.
- 414 tests passent, la photographie est **identique** sans nouvel enregistrement (c'est la preuve que `flow` redit exactement ce que disaient les types), clippy et `cargo fmt --check` sont propres.

Décisions prises seul :
- `broker_type` subsiste en deux endroits hors des tests : le champ `BrokerOperation.broker_type` du contrat (le type tel que le courtier l'écrit, gardé pour l'audit) et l'`INSERT` de `repo::transactions_upsert` qui l'écrit dans la colonne. Aucune lecture n'en dépend. Le plan demandait une recherche vide « sauf l'affichage brut de l'audit s'il existe » : cet affichage n'existe pas, et ces deux endroits sont l'écriture de l'audit.
- Une ligne de `transactions` dont le `flow` n'est pas connu de cette version (écrite par une version plus récente) fait échouer l'estimation fiscale avec une erreur de lecture plutôt que d'être comptée de travers. Le `CHECK` de la table l'empêche aujourd'hui.
- `accounts.kind` inconnu : même traitement dans l'estimation fiscale (avant : traité comme crypto). Le `CHECK` de la table l'empêche aussi. Un périmètre d'écran inconnu (`bilan`) est une erreur `Compte inconnu`, plus un silence.
- Les lectures qui ne sont pas des calculs gardent tous les comptes : `accounts` pour la synchronisation, `tracked_isins` et `isins_held_since` pour savoir quels cours suivre et quelles clôtures lire.

## Étape 7 — Lot 87 : garde-fous

À regarder :
- Rien de visible. 421 tests passent, photographie identique, clippy et `cargo fmt --check` propres.
- `tr/read_only.rs` : quatre tests de lecture seule. Les topics WebSocket et les chemins HTTP que `tr/` envoie sont comparés à la table de `docs/connecteurs.md` (section « La liste autorisée »), dans les deux sens : un appel nouveau sans ligne fait échouer le test, une ligne que plus rien n'utilise aussi. Les deux écritures de la liste de suivi sont les seules lignes `écriture` ; les trois `POST` sont la connexion, son code et la demande d'export ; aucune méthode `PUT`, `DELETE` ni `PATCH` n'existe dans `tr/` ; l'adresse de Trade Republic n'est nommée qu'à l'intérieur de `tr/`. Essai volontaire : un topic `cancelOrder` ajouté à `tr/topics.rs` fait échouer le test (« not on the list ») ; annulé.
- `docs/connecteurs.md` : les six étapes pour ajouter un courtier.
- `broker/fictif.rs`, compilé dans les tests seulement : un courtier fictif avec un compte comptant et un compte à effet de levier. Il est déclaré (variante, fichier, ligne du catalogue) et synchronisé (comptes, positions, opérations écrits sous sa connexion `fic`, `last_sync_at` de `fic` renseigné et pas celui de `tr`) sans qu'un fichier de `sync/` (au-delà de son ouverture, voir ci-dessous), `domain/` ou `views/` change. Les calculs ne lisent que son compte comptant.

Décisions prises seul :
- **Le dernier `match` sur un courtier de `sync/` est sorti dans `broker/`** (`Connector::open`, avec `Links`) : sans cela, ajouter un courtier aurait demandé de toucher `sync/broker.rs`. Les deux seules lignes ajoutées à `sync/mod.rs` pour ce lot sont deux re-exports réservés aux tests (`store_holdings`, `store_operations`) pour que le courtier fictif écrive comme la synchronisation.
- **Le lot écrit enfin la connexion dans les données.** Un second connecteur n'aurait pas pu écrire sous son identifiant avec le code du lot 85 : `repo::account_save`, `positions_replace_for` et `transactions_upsert_for` écrivent `connection_id`, `external_id`, `family` et `currency`, et `broker::account_id` donne l'identifiant d'un compte (inchangé pour `tr`, `<connexion>:<identifiant>` pour une autre connexion). Les anciennes fonctions restent, pour la connexion `tr` : aucune ligne écrite pour Trade Republic ne change (`export-csv-attendu.txt` identique). `last_transaction_ts` ne regarde plus que les opérations de la connexion.
- Le courtier fictif, étant à lui seul le test, a des données écrites en dur et un accès par fichier. Sa couleur et son pays sont fictifs eux aussi.
- Cinq appels de `tr/topics.rs` n'ont aucun appelant aujourd'hui (`instrumentSuitability`, `neonSearchTags`, `timelineTransactions`, `timelineDetailV2` et le chemin `relationships`) : ils sont sur la liste, avec la mention, plutôt que supprimés. À toi de dire si le code mort doit partir.

## Étape 8 — Lot 89 : état initial, coffre d'essai et base de démonstration

Fait :
- **Coffre d'essai (D10).** En version de développement, quand `VIGIE_DATA_DIR` est défini, `secrets.rs` utilise le service `mon-suivi-essai` au lieu de `mon-suivi`. La version publiée (`cfg(not(debug_assertions))`) garde `mon-suivi` et ignore la variable. Test `a_copy_of_the_data_has_its_own_vault` : il vérifie la fonction qui choisit le service, sans lire ni écrire aucun coffre. Avant ce lot, une base d'essai ouverte avec `VIGIE_DATA_DIR` lisait les vrais identifiants et se connectait au vrai compte.
- **Base de démonstration.** Test ignoré `ecrire_base_demo` (`photographie.rs`) : écrit `mon-suivi.db` dans `VIGIE_DEMO_DIR` à partir de `tests/photographie/base_v8.sql`, la migre en v9 et date la synchronisation de `tr` du 15/12/2026 à 18:02 (Paris), pour que la carte dise « Déconnecté · données du 15/12 à 18:02 ». Il refuse d'écraser une base existante.

Pour l'ouvrir en développement, sans toucher à la vraie base ni au vrai coffre :

```powershell
$env:VIGIE_DEMO_DIR = "$env:TEMP\vigie-demo-essai"
cargo test --manifest-path app/src-tauri/Cargo.toml ecrire_base_demo -- --ignored --nocapture
$env:VIGIE_DATA_DIR = $env:VIGIE_DEMO_DIR
cd app; npm run tauri dev
```

Une base vierge pour le premier scénario : un `VIGIE_DATA_DIR` qui pointe vers un dossier vide. Avant tout essai, vérifier que le coffre d'essai est vide (`cmdkey /list:mon-suivi-essai*` ne doit rien montrer).

### État de départ (relevé avant tout changement)

- Vigie 0.10.1, SQLite v9, `main` après `d875ec2` (plan de l'étape 8), copie de travail propre.
- `rustc 1.100.1`, `node v26.13.1`.
- `cargo test` : 421 passés, 6 ignorés, 0 échec (6,6 s de tests, 10 s avec la compilation à chaud). `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` et `npx tsc --noEmit` (2,2 s) sont propres.

### Inventaire (PLAN-8 § 8, lot 89)

**Appels de `state.channel()` et `state.history_channel()`**, et ce que l'écran fait de `NotConnected` :

| Fichier | Ligne | Fonction | Sans connexion aujourd'hui | Comportement visé |
|---|---|---|---|---|
| `commands.rs` | 717 | `day_curve` (`history_channel`) | Erreur `NotConnected`. `main.ts` (`showDayCurve`) la capte, la met dans la console (`report`) et redemande 10 s plus tard (`DAY_CURVE_RETRY_MS`) | Rien n'est demandé ; la courbe reste vide ; elle est redemandée à `connections-changed` (lot 91) |
| `commands.rs` | 779 | `day_sparks` (`history_channel`) | Idem (`showDaySparks`), réessais toutes les 10 s | Idem, pour les mini-courbes de la liste et du ruban |
| `commands.rs` | 997 | `instrument_get`, fiche d'un titre jamais lu | `if let Ok` : pas d'erreur, mais la fiche reste vide sans le dire | Phrase « Fiche pas encore lue : elle le sera à la prochaine connexion. » |
| `commands.rs` | 1303 | `watchlist_add` | Erreur `NotConnected` : l'appelant (`chartView.ts:1189`, `ficheView.ts:267`, `palette.ts:142`) la laisse remonter | Bouton inactif, info-bulle « Demande une connexion à jour. » |
| `commands.rs` | 1311 | `watchlist_remove` | Idem (`chartView.ts:1189`, `ficheView.ts:267`) | Idem |
| `commands.rs` | 1324 | `search` | Erreur `NotConnected` : la palette (`palette.ts:104`) et la comparaison (`compareMenu.ts:68`) la reçoivent | Recherche locale, phrase de tête du § 5.4 |
| `views/comparaison.rs` | 73 | lecture d'une fiche pour la comparaison | `if let Ok` : silencieux | Ce qui est en base, sans erreur : rien à changer côté Rust |
| `views/evenements.rs` | 492 | actualisation des évènements d'un titre | `let Ok … else return false` : silencieux | Rien à changer |
| `views/fiche.rs` | 642 | actualisation des détails et actualités de la fiche | `let Ok … else return` : silencieux | Rien à changer |

Aucun de ces appels n'écrit au journal des erreurs quand la connexion manque. Les erreurs qui s'y enregistrent (`record_error("TRADE_REPUBLIC", …)`) viennent des réponses du serveur, pas de l'absence de connexion. **Complément au tableau du § 5.4 : aucune ligne à ajouter, mais `day_curve` et `day_sparks` ne passent pas par le journal : leur erreur va seulement à la console, ce qui est déjà « sans journal ».**

**Lectures de l'événement `status` et de `authStatus` dans `src/`** (tout est dans `main.ts` et `loginView.ts`, deux fichiers) :

| Fichier | Ligne | Usage |
|---|---|---|
| `api.ts` | 856 | `authStatus()` : commande `auth_status` |
| `api.ts` | 959 | `onStatus()` : événement `status` |
| `main.ts` | 101, 111, 112 | `createLoginView`, `onStatus(apply)`, `apply(await authStatus())` : l'écran de connexion et l'indicateur du haut |
| `ui/loginView.ts` | 56 | `update(status)` : tout l'écran de connexion |
| `ui/statusPanel.ts` | 88 à 180 | `update(status)` : l'indicateur, le panneau d'état et le bouton de déconnexion |

**Vues et tuiles sur une base sans compte.** Aujourd'hui, sur une base sans identifiant, l'écran de connexion recouvre tout : aucune capture de ces vues n'est possible sans le retirer, ce qui est le lot 92. La liste vient donc de la lecture du code, et **les captures sont reportées au lot 92**, qui les prend sur la base vierge (premier scénario du § 7.2) :

| Vue | Contenu sur une base sans compte, d'après le code | État vide à écrire |
|---|---|---|
| Marchés | Graphique sans titre, liste de suivi, panneau des gains, panneau du jour, tuile du briefing, ruban : rien à afficher, courbe du jour vide | Oui (`etatVide`) |
| Bilan, page longue | Une dizaine de sections (vue d'ensemble, à venir, gains, répartition, risque, coûts, positions) remplies de zéros ou vides ; les dividendes attendus se masquent seuls quand le total est nul (`bilanView.ts:469`) | Oui, en tête |
| Bilan, tableau de bord | Tuiles `valeur`, `annee`, `rendement`, `dividendes`, `courbe`, `repartition`, `periodes`, `positions`, `mouvements`, `avenir`, `mois`, `jours` : à vérifier une à une | Oui, en tête |
| Fiche | S'ouvre sur un titre ; « Tu ne détiens pas ce titre. » (`ficheView.ts:473`), « Aucune opération. » (`ficheView.ts:903`) existent déjà | Non |
| Fiscalité | Lignes vides déjà écrites (`fiscaliteView.ts:239`, `302`, `497`, `522`, `544`, `573`, `604`) | Oui, en tête seulement |
| Actualités | « Aucune action ni crypto en portefeuille. » existe déjà (`actualitesView.ts:139`) | Non, ou à harmoniser |
| Miroir | À vérifier : aucune phrase vide trouvée dans `miroirView.ts` | À vérifier |
| Projection | « Aucune moyenne passée disponible » (`projectionView.ts:222`) seulement | Oui, à vérifier |

Ce qui reste à faire, pour les lots suivants : le tableau du § 5.4 est complet (rien ajouté) ; les captures de la dernière colonne sont prises au lot 92.

Écart au plan : l'inventaire « avec capture » n'est pas fait au lot 89 pour la raison ci-dessus. Il n'y a aucun moyen d'afficher ces vues sans l'écran de connexion avant le lot 92.

## Étape 8 — Lot 90 : état des connexions

Rien de visible : l'écran n'appelle encore rien de nouveau. 438 tests passent (7 ignorés), photographie identique, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` et `npx tsc --noEmit` propres.

Fait (voir `docs/connecteurs.md`, section « Lire les connexions ») :
- `ConnectionStatus` (six valeurs), `status_of`, `ConnectionsView` (`connections`, `marketLive`, `toReview`) et `connections_list()` qui le rend. La règle des dix minutes et l'exclusion des écarts de quantité de `statusPanel.ts` sont reprises en Rust ; l'écran ne les perd qu'au lot 94.
- Valeur par connexion : `Entry` porte `connection_id` ; la valeur d'une connexion est la somme de `Entry::value` de ses comptes. Test sur la base figée : la somme des valeurs des connexions égale le total de `portfolio_summary_at("ALL")` à 0,005 € près, avec cours en direct et avec dernières clôtures. Avec le courtier fictif, chaque valeur ne compte que ses comptes comptants.
- `catalogue_list()` ; couleur de Trade Republic `#c3cad5`, à vérifier dans les deux thèmes au lot 94.
- Événement `connections-changed` : à `mark_synced` (donc à chaque lecture de positions ou d'opérations), à chaque changement de statut de la session, à chaque erreur écrite sous la source d'un courtier ; pas à une erreur de Yahoo (tests).
- `Request::Now`, `connection_sync(id)` et `connections_sync_all()` ; deux demandes rapprochées n'en font qu'une (`NowGate`). Sans connexion vivante : `NotConnected`, rien au journal (test).
- Identifiants présents : lus une fois au démarrage (`prepare_resume`), suivis à la connexion et à la déconnexion (`TrSession::credentials_saved`).
- `VIGIE_ESSAI_ETAT` (`code`, `attente`, `reconnexion`) : force l'état annoncé par la session, en développement et avec `VIGIE_DATA_DIR` seulement (test : sans effet sans `VIGIE_DATA_DIR`).

Écarts au plan, à confirmer :
1. **Trois champs de plus** que ceux du § 2, nécessaires aux lots suivants : `action` (`CODE` ou `CONFIRMATION`, sur `ConnectionView`) pour distinguer « Code demandé » de « Confirme sur ton téléphone » quand `authStatus` ne sera plus lu ; `serviceFailing` (sur `ConnectionsView`) pour que l'indicateur dise « un service ne répond plus » sans la règle des dix minutes de `statusPanel.ts` ; et `NOT_SET_UP` n'a pas de carte, donc n'est jamais rendu dans `connections`.
2. **`available` suit l'état, pas la ligne.** La ligne `tr` existe dans toute base v9 (D6). Un courtier est donc `available` tant que sa connexion est `NOT_SET_UP`. `catalogue_list` calcule pour cela les mêmes cartes que `connections_list`.
3. **`store_holdings` et `store_operations` reçoivent l'`Emit`** pour dire `connections-changed` au moment où elles datent la connexion ; leurs appelants de test passent `sync::silent()`.
4. **`photographie.rs`** : le fichier temporaire de la base figée porte maintenant un compteur, parce que trois tests l'ouvrent côte à côte.

## Étape 8 — Lot 91 : sources sans connexion

442 tests passent (8 ignorés), photographie identique, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` et `npx tsc --noEmit` propres.

Fait, ligne par ligne du tableau du § 5.4 (l'inventaire du lot 89 n'a rien ajouté) :
- **Recherche (Ctrl K) et recherche de la comparaison.** `search` répond maintenant `{ hits, limited }`. Sans canal de marché, elle cherche dans `instruments` (nom, ISIN, symbole, sans accent ni casse, tous les mots de la requête, 20 résultats, titres détenus d'abord) et dit `limited`. L'écran écrit alors en tête « Recherche limitée aux titres déjà connus : Trade Republic n'est pas connecté. » ; le nom vient de la connexion qui porte la source (`src/marche.ts`), pas du code. Tests : accents, ISIN, symbole d'une crypto, détenus d'abord, 20 au plus, prix du jour repris du `PriceBoard`. La recherche ne lit que la base.
- **Ajouter ou retirer un suivi.** Boutons de la fiche et du graphique inactifs, info-bulle « Demande une connexion à jour. ». Ctrl + Entrée dans la palette ne fait rien sans source.
- **Courbe du jour et mini-courbes.** `showDayCurve` et `showDaySparks` ne demandent plus rien sans source de marché ; les réessais de 10 s ne font plus d'appel et attendent `connections-changed` (`onMarketChange`).
- **Fiche d'un titre jamais lu.** `instrument_get` rend `sheetRead` ; la fiche écrit « Fiche pas encore lue : elle le sera à la prochaine connexion. » sous le prix, quand elle n'est pas lue et qu'aucune source ne répond.
- **Alertes de cours.** « Les alertes de cours attendent des cours en direct. » en tête du panneau, tant qu'aucune source ne répond.
- **Actualités, évènements, comparaison.** Rien à changer : les appels Rust sont déjà silencieux (`if let Ok(channel)`), ils lisent la base.
- **Rien n'est écrit au journal** : aucun de ces chemins n'appelle `record_error` quand la connexion manque.
- `src/marche.ts` lit `connections_list` au démarrage et à chaque `connections-changed` ; c'est le seul endroit où l'écran apprend si la source répond (`marketLive`, D5).
- `mesures_etape8` (test ignoré) mesure `connections_list` et la recherche locale ; les chiffres définitifs sont relevés au lot 95.

**Pas encore vérifié, à faire au lot 92** : le critère « vérifié sur la base de démonstration sans identifiant, journal vide pendant cinq minutes d'usage » demande de voir les vues dans la vraie fenêtre. L'écran de connexion les recouvre encore jusqu'au lot 92 (voir `blocages.md`, lot 89). Ce lot est donc testé par les tests Rust et le typage seulement.

Écarts au plan :
1. `search` change de forme de réponse (`{ hits, limited }`) : il fallait que le cœur dise à l'écran que la liste est limitée, sans que l'écran teste l'état d'un courtier.
2. Le critère « sans connexion » de la recherche est la présence du canal (`state.channel()`), pas l'état `Connected` : entre `Connected` et l'ouverture du canal, la recherche locale répond au lieu d'une erreur.

## Étape 8 — Lot 92 : ouvrir sans écran de connexion

Vigie s'ouvre toujours : plus aucun écran ne recouvre l'application au démarrage.

- `loginView.ts` n'est plus un écran plein cadre : `createLoginView(host)` monte le formulaire (`.form-connexion`) dans la vue Connexions. Le titre devient « Connexion à Trade Republic » (le formulaire reste le seul endroit propre à un courtier) et la note « Accès non officiel : Trade Republic ne documente pas cette interface, elle peut cesser de fonctionner à tout moment. Vigie ne passe aucun ordre. » s'y ajoute.
- La garde clavier `.ecran-connexion:not([hidden])` de `main.ts` est supprimée. Revue des raccourcis : les lettres seules (D, F, L, G, I, S) sont gardées par `plain` (pas de saisie en cours dans input, select ou textarea) ; les Ctrl + chiffre par `!typing`. Aucun raccourci n'agit donc dans le formulaire.
- Vue `"connexions"` (D2) : sans Ctrl + chiffre, jamais mémorisée comme vue de départ (`showForNow`, et la liste de `read("view", oneOf(...))` ne change pas).
- États vides (`src/ui/etatVide.ts`) : « Aucun compte pour l'instant. » et le bouton « Ajouter un courtier » en tête de Marchés, Bilan, Fiscalité, Miroir et Projection, sans nom de courtier. Le reste de la vue se masque tant qu'il n'y a aucun compte (`.sans-compte`).
- Premier lancement (D7) : sans connexion configurée, Vigie s'ouvre sur Connexions.
- L'indicateur de la barre du haut (`statusPanel.ts`) est déjà réécrit sur `connections_list` : « Aucun courtier » / « {courtier} · {état} » / « N courtiers · à jour ou k à revoir », suivi de « · un service ne répond plus » au besoin. Le panneau liste une ligne par connexion et porte « Gérer les connexions ». Le nom de courtier vient des cartes, jamais du code (il fallait cela dès ce lot pour le critère de grep du lot 93).
- `scripts/etape8.html` : banc d'essai qui charge le vrai `index.html` et `src/main.ts` avec `mockIPC`, sans cœur Rust. Scénarios `#vierge`, `#demo`, `#connecte`, `#code`, `#attente`, `#reconnexion`, `#panne`, `#discret` (changer de scénario demande de recharger la page). Lancement : `npx vite --port 1420` puis `http://127.0.0.1:1420/scripts/etape8.html#vierge`.

Vérifié dans le volet navigateur, sur ce banc d'essai : `#vierge` s'ouvre sur Connexions (formulaire et note), indicateur « Aucun courtier », états vides sur Marchés et Bilan ; `#demo` s'ouvre sur Marchés, indicateur « Trade Republic · déconnecté » (gris) ; `#code` : indicateur ambre, panneau avec la ligne de connexion, « Gérer les connexions » ouvre Connexions à l'étape du code.

Vérifié sur la vraie application (cœur Rust compilé, base de démonstration, coffre d'essai, proxy mort `HTTPS_PROXY=http://127.0.0.1:9`) : elle démarre et reste ouverte plus de deux minutes, le journal de sortie ne contient aucune erreur. Je n'ai pas piloté la fenêtre native.

**Pas vérifié dans la vraie fenêtre** : le parcours « Formulaire hors réseau » (ouvrir le formulaire et lire son erreur) et le critère « journal vide pendant cinq minutes d'usage » du lot 91. Ils restent à faire à la main ; le cœur est couvert par les tests Rust.

Écarts au plan :
1. La vue Connexions existe dès le lot 92, réduite au formulaire, pour que D7 (premier lancement) fonctionne ; le lot 93 la complète.
2. `statusPanel.ts` est réécrit dès ce lot, pas au lot 94 (le lot 93 doit pouvoir satisfaire son critère de grep) ; le lot 94 reprend le texte de la barre, le bandeau plein écran et la barre d'état du plateau.
3. `serviceName(source)` retrouve le courtier par `broker === source` dans les cartes.

## Étape 8 — Lot 93 : écran Connexions

La vue du § 5.2, entière : `src/ui/connexionsView.ts`.

- Titre, phrase de tête et bouton « Tout synchroniser » (inactif sans connexion « à jour »).
- Une carte par connexion, dans l'ordre de `connections_list` : pastille aux initiales (texte noir ou blanc selon la couleur), libellé, comptes (« PEA · CTO · Crypto »), type d'accès et familles, valeur (masquée en mode discret ; « cours de clôture » si `valueIsClose`), date des données, état en couleur, bouton principal (« Se connecter » si déconnectée, « Saisir le code » si le code est demandé) et menu « ••• ».
- Menu : « Synchroniser maintenant » (si à jour), « Ce que donne cette connexion » (descend au tableau), « Se déconnecter et oublier mes identifiants », avec la confirmation « Vigie garde tes données, mais ne les mettra plus à jour. » dans la carte même (pas de boîte de dialogue : Vigie n'en a pas hors de celles de Claude).
- Panneau de connexion à droite de la carte, dessous en fenêtre étroite (`flex-wrap`). Il montre le formulaire du courtier tant qu'une étape attend, puis se ferme de lui-même quand la connexion est à jour ou se reconnecte.
- « Ajouter un courtier » : les entrées `available` du catalogue, groupées par type d'accès. Sans formulaire connu : « Pas encore disponible », inactif. Aucune entrée : « Vigie ne sait lire que ces courtiers pour l'instant. »
- Tableau « Ce que donne cette connexion » : Positions, Opérations, Cours en direct, Liste de suivi, Document fiscal, « oui » ou « non », et la phrase du bas.
- Une base sans connexion n'a que le titre, l'ajout et, si on en ouvre un, le panneau.
- Le formulaire part dans `src/ui/connexions/tradeRepublic.ts` (étapes, textes et codes d'erreur inchangés) ; `formulaires.ts` est la seule table code du catalogue → formulaire. `loginView.ts` disparaît.
- Entrée « Connexions » dans la palette (Ctrl K, dès « con »).
- Une reconnexion en arrière-plan n'ouvre plus rien d'elle-même : `reveal()` n'ouvre le panneau sur l'étape du code que lorsque la personne ouvre la vue (indicateur, « Gérer les connexions », palette, bouton des états vides).

Critère du § 0.5 : « Trade Republic » et `TRADE_REPUBLIC` ne figurent plus ni dans `connexionsView.ts`, ni dans `statusPanel.ts`, `etatVide.ts`, `main.ts`, ni dans l'entrée de la palette. Le code `TRADE_REPUBLIC` n'apparaît dans `src` que dans `formulaires.ts`. `npx tsc --noEmit` et `npm run build` passent.

Vérifié dans le volet navigateur, sur le banc d'essai à cœur simulé : `#demo` (carte déconnectée, panneau du formulaire à droite, menu, confirmation de déconnexion), `#vierge` (ajout, panneau ouvert depuis la liste), `#code` (indicateur → « Gérer les connexions » → panneau déjà sur l'étape du code), palette.

Pas vérifié dans la vraie fenêtre : le formulaire contre le vrai cœur (connexion réelle, jamais tentée par moi) ; « Synchroniser maintenant » n'a été vu que par ses tests Rust (lot 90).

Écarts au plan :
1. **« Se déconnecter » appelle `auth_logout`**, la seule déconnexion du cœur. Elle agit sur la session unique ; tant que Trade Republic est le seul connecteur réel, c'est exact. Un deuxième courtier demandera une commande `connection_logout(id)` (hors de cette étape, qui n'ajoute aucune commande de ce genre).
2. « Positions » et « Opérations » sont « oui » pour toute connexion : le contrat du connecteur les impose, `Capabilities` n'en porte pas de drapeau.
3. Le panneau se ferme quand l'état devient « à jour » **ou** « reconnexion », pas seulement « à jour » : le formulaire n'a plus rien à demander dans les deux cas.

## Étape 8 — Lot 94 : barre du haut, ruban et zone de notification

- **Indicateur** (`statusPanel.ts`, déjà réécrit aux lots 92 et 93) : toujours visible, il résume « Aucun courtier », « {courtier} · {état} » ou « N courtiers · à jour / k à revoir », sa couleur suit le pire état, et « · un service ne répond plus » s'y ajoute sur une erreur récente d'un autre service. Il lit `connections_list` (plus `authStatus`), et la règle des dix minutes n'existe plus qu'en Rust.
- **Panneau d'état** : une ligne par connexion en tête, « Gérer les connexions » (ouvre la vue Connexions), puis le journal, « Version » et « Fenêtre ». **« Se déconnecter et oublier mes identifiants » a quitté ce panneau** pour le menu de la carte (lot 93).
- **Ruban du plein écran** : le même résumé (c'est le même sélecteur `.connexion` qui alimente la barre et le ruban ; contrôlé dans le DOM : mêmes textes).
- **Zone de notification** (`tray.rs`) : « Hors ligne » est remplacé par « Données du 15/12 à 18:02 » (date de Paris, la plus récente de `data_as_of` parmi les connexions) quand rien n'est connecté et qu'une date existe, sinon « Aucun courtier ». Tests : date, absence de date, `last_data` (plus récente de toutes), et les tests existants adaptés à la nouvelle signature de `texts`. Ce texte lit `connections::list` à chaque tour de cinq secondes seulement tant que rien n'est connecté (une lecture d'une table de quelques lignes).
- **Carte** : l'état dit « Code demandé » ou « Confirmation attendue » (et non « Action demandée »), d'après `action`. Un clic sur l'indicateur puis « Gérer les connexions » ouvre le panneau sur l'étape attendue pour le code **et** pour la confirmation (le décompte), ce que le tableau du § 7.2 demande (« code demandé, confirmation, reconnexion »). Pour la reconnexion, il n'y a pas d'étape à montrer : la carte dit « Reconnexion… ».

Captures (`docs/captures/etape8/`, 11 images, **banc d'essai à cœur simulé : chiffres inventés, aucune donnée réelle**) : base vierge (Connexions, état vide du Bilan), base de démonstration, code demandé (panneau d'état puis vue), confirmation, reconnexion, mode discret, à jour, thème clair, fenêtre étroite.

Pas fait, faute de pilotage de la fenêtre native : la recette sur la vraie application avec `VIGIE_ESSAI_ETAT`. Le banc d'essai remplace le cœur par `mockIPC`, donc les captures disent ce que l'écran fait de chaque réponse du cœur, pas ce que le cœur répond. Les captures de la base de démonstration montrent la barre et les vues vides : le banc d'essai n'a pas de titres ; les chiffres de la photographie se vérifient par les tests Rust. La fenêtre étroite n'a pu être éprouvée qu'à la largeur du volet (l'indicateur y est réduit à sa pastille, titre complet en info-bulle ; le panneau passait sous la carte en largeur réduite pendant les essais). Le thème clair et le thème sombre rendent la pastille `#c3cad5` lisible.

Écarts au plan :
1. Le texte de la zone de notification utilise `market_live` (session connectée) pour dire le gain du jour, comme avant, et « rien n'est connecté » en est le contraire ; il ne lit pas encore l'état par connexion. Avec un seul courtier réel, c'est identique.

## Étape 8 — Lot 95 : livraison, cible 0.11.0

Versions à 0.11.0 : `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`. `NOUVEAUTES.md` : section 0.11.0 (le texte du plan, tel quel). **Pas de migration** : `SCHEMA_VERSION` reste à 9, donc rien à dire sur la base dans les nouveautés ; la phrase « une Vigie plus ancienne ne pourra plus l'ouvrir » des versions précédentes n'y est pas.

Mesures : voir `mesures.md`. Tout est dans les 10 % du lot 88 (plus fort écart +6,7 %, sur une première lecture isolée), `connections_list` 7,6 ms (plafond 20), recherche locale 0,1 à 0,5 ms (plafond 50).

Qualité, sur `main` après le lot 94 et la bascule de version : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `npx tsc --noEmit` propres ; `cargo test` : 443 passés, 8 ignorés (dont les mesures et `ecrire_base_demo`), 0 échec ; `photographie` identique à chaque lot, sans réenregistrement ; `tr/read_only.rs` et la liste autorisée de `docs/connecteurs.md` n'ont pas bougé (aucun appel nouveau à Trade Republic).

**Mise à niveau fictive 0.10.1 → 0.11.0, sur la base de démonstration** : la base est celle de `ecrire_base_demo` (jeu figé du lot 81 migré en v9, datée du 15/12 18:02), avec le coffre d'essai (`mon-suivi-essai`, vide). Entre la 0.10.1 et la 0.11.0, le code de `db/` ne change que par trois lectures ajoutées dans `repo.rs` (ni migration, ni table, ni colonne), donc la base que laisse la 0.10.1 est celle qu'ouvre la 0.11.0. J'ai lancé la 0.11.0 (version de développement) sur cette base, avec `VIGIE_DATA_DIR`, `HTTPS_PROXY=http://127.0.0.1:9` (rien ne sort), pendant environ 100 secondes, puis comparé chaque table avant et après (nombre de lignes et empreinte du contenu) :
- `user_version` : 9 avant, 9 après ;
- toutes les tables **identiques**, sauf `settings` (3 lignes de plus : `ui.evenements`, `ui.discret`, `ui.isin`, l'état de l'écran) et `app_errors` ;
- `app_errors` : 3 lignes, toutes de la source `YAHOO` (« error sending request » : le proxy mort que j'ai mis exprès, que Yahoo suit comme tout `reqwest`). **Aucune ligne de Trade Republic ni de « non connecté »** : l'absence de connexion n'écrit rien au journal. Le journal de sortie dit la même chose, plus un échec de la recherche de mise à jour (même cause).

Ce que cet essai ne montre pas : la fenêtre native n'a pas été pilotée (voir lots 92 et 94), donc le parcours « Formulaire hors réseau » et la recette `VIGIE_ESSAI_ETAT` restent à faire à la main.

L'installeur est construit par `npx tauri build` (voir le compte rendu), non signé pour la mise à jour automatique : la clé de signature (`~/.tauri/vigie.key`) demande un mot de passe que je n'ai pas et que je n'ai pas à utiliser. La publication (tag, poussée, action GitHub) reste à l'utilisateur.

### Prêt pour l'étape suivante (l'import de relevé pour les courtiers au comptant sans API)

- `Capabilities.access` connaît déjà `FILE_IMPORT` et `MANUAL` ; la vue Connexions les groupe et les étiquette (« Import de relevé », « Saisie manuelle »).
- Une ligne du catalogue suffit à faire apparaître un courtier dans « Ajouter un courtier » ; sans entrée dans `formulaires.ts`, elle est inactive (« Pas encore disponible »). Le panneau est le même pour un formulaire de saisie que pour un dépôt de fichier.
- `marketLive` et `NEEDS_CONNECTION` sont là pour un compte sans cours en direct : recherche locale, suivi inactif, fiche « pas encore lue ».
- La barre du haut, le panneau d'état, le ruban et la zone de notification lisent `connections_list` et n'ont rien à changer pour une deuxième carte (« 2 courtiers · à jour », une ligne par connexion).
- Restent à traiter, comme le plan le prévoit : les cours Yahoo d'un compte sans cours en direct ; le retrait d'une connexion avec ses données (D9) ; une seconde connexion d'un même courtier (D8) ; et **`connection_logout(id)`** : « Se déconnecter » appelle `auth_logout`, la seule déconnexion du cœur (lot 93, écart 1).

## Après le lot 95 : onglet « Connexions »

Écart voulu au plan (D2 disait « sans onglet ») : sur demande de Nicolas, après son essai en dev, un onglet « Connexions » ferme la barre du haut (`index.html`, `data-vue="connexions"`). Avec un compte déjà connecté, l’écran n’était atteignable que par l’indicateur puis « Gérer les connexions », ou par Ctrl K : trop caché. Le reste de D2 tient : pas de Ctrl + chiffre, vue jamais mémorisée comme vue de départ. Vérifié sur le banc d’essai (cœur simulé) ; fenêtre native pas encore confirmée par l’utilisateur.

## Étape 9 — Lot 96 : lire la référence d'IG, trancher les inconnues

Livré : `docs/ig.md` (appels de lecture, décisions D2, D4 et D6, liste « à confirmer »), `docs/ig-samples/` (cinq réponses **inventées**), `src-tauri/src/ig/` (`models.rs` : les formes des réponses, `amount_of` et `size_of` pour les montants en texte ; six tests sur les échantillons). Aucun appel réseau, aucun écran, aucun calcul.

Écarts au plan :

1. **La référence officielle d'IG n'a pas pu être lue** : le site refuse les lectures automatisées (500 puis 403) et je ne l'ai pas contourné. Les chemins, versions et champs viennent du guide public d'IG pour l'authentification et du code d'un client libre (`trading-ig`). Les échantillons sont donc écrits à la main à leur forme. `docs/ig.md` liste les huit points à confirmer sur le compte démo de l'utilisateur.
2. **Le serveur IG fictif passe au lot 98**, avec le client qu'il sert à tester (PLAN-9 le plaçait au lot 96).
3. **D4 : le plan disait « sans migration », c'était faux** (voir `blocages.md`). Après accord de l'utilisateur, un marché IG vit dans `lev_instruments` (clé `epic`), avec la migration v10 additive du lot 97. Les lots sont renumérotés : 97 migration, 98 connecteur, 99 connexion, 100 calcul, 101 total par courtier, 102 cours, 103 livraison.
4. **`PUT /session` autorisé** par l'utilisateur le 18 décembre 2026 (voir `docs/ig.md`, D2) : lire un second compte IG change le compte de la session, sans ordre ni changement du compte. PLAN-9 § 0.4 le dit maintenant ; le test de lecture seule du lot 98 l'autorise, lui seul.


## Étape 9 — Lot 97 : un lieu pour un compte à levier (migration v10)

Livré : `db/migrate_v10.sql` (six tables, rien d'autre), `SCHEMA_VERSION` à 10, `db/leverage.rs` (écritures et lectures : compte, soldes, marchés, positions remplacées à chaque lecture, cours, opérations écrites une fois), PLAN-9 révisé (§ 3, D4, lots renumérotés).

Vérifié :
- `version_10_only_adds_its_tables` : depuis la base figée du lot 81 passée en v9, **toutes les tables qui existaient ont la même structure et les mêmes lignes** après la v10 ; les tables ajoutées sont exactement les six, et vides.
- `a_failing_version_10_leaves_the_base_at_version_9` : une v10 qui échoue en route ne laisse rien et garde la v9.
- `a_leveraged_account_and_its_figures_are_stored` : les contraintes refusent un type de compte inconnu, un sens autre que `BUY`/`SELL`, une position sur un marché ou un compte inconnu, un `flow` hors liste, un compte en double.
- Les anciens tests de version passent à 10 ; une base v11 est refusée ; une base v1 mise à niveau compte 43 tables (37 + 6).
- `cargo test` : tout passe, **photographie identique, jamais réenregistrée**. `fmt` et `clippy -D warnings` propres.

Une précision sur `blocages.md` : PLAN-7 (D7) prévoyait déjà qu'un compte à levier puisse vivre dans `accounts` (famille `LEVERAGED`, exclue des calculs, test `a_leveraged_account_is_read_by_no_calculation`). Cela ne tient que pour une quantité par titre. Le sens, le niveau d'ouverture, la marge, le solde et la clé `epic` n'y ont pas de place : c'est pour cela que la migration reste nécessaire, et additive.

Pas encore fait, volontairement : la base réelle de l'utilisateur n'est pas migrée ici. Elle le sera au premier lancement de la version qui contiendra la v10 ; la mise à niveau fictive sur la base de démonstration se refait au lot 103.

## Étape 9 — Lot 98 : le connecteur IG en lecture seule

Livré : `ig/mod.rs` (le client : session, choix du compte, comptes, positions, historique page par page, cours par cinquante ; rythme de dix appels par minute ; nouvel essai après un refus de quota, trois fois au plus ; reconnexion si les jetons expirent, en relisant le même compte), `ig/faux_serveur.rs` (un serveur local qui rejoue les échantillons et garde ce qu'il reçoit), `ig/read_only.rs` (le test de lecture seule), `broker/ig.rs` (le contrat : comptes, positions, opérations, cours), les types du contrat d'un courtier à levier dans `broker/model.rs`, la liste autorisée d'IG dans `docs/connecteurs.md`.

Vérifié (23 tests de plus, **480 en tout, tous passent**, photographie identique, `fmt` et `clippy -D warnings` propres) :
- Ce que le client envoie, vu du faux serveur : seulement les six appels de la liste ; la clé d'API partout, les jetons partout sauf à l'ouverture ; **le mot de passe seulement dans l'ouverture de session**, jamais dans une adresse ; un refus de connexion ne répète aucun identifiant ni la clé.
- Le test de lecture seule compare `Call` (méthode, chemin, version) à la table de la documentation, refuse tout `DELETE`, `PATCH` ou chemin de négociation, n'accepte une écriture que sur `/session`, et vérifie que le code n'envoie que par un seul endroit. Contrôle par mutation : un `Method::DELETE` ajouté dans le code le fait échouer. Il avait d'abord passé à vide (il ne lisait que l'en-tête du fichier, à cause d'un `#[cfg(test)]` sur une déclaration de module) : corrigé, puis éprouvé comme ci-dessus.
- Un compte d'un autre type (actions, ISA) est signalé, pas lu ; un sens de position inconnu, une date ou un montant illisibles sont dits en problème, pas devinés ; un type d'opération inconnu est gardé en `OTHER` et signalé.

Écarts au plan :
1. **IG n'est pas encore une variante de `Connector`** ni une ligne du catalogue : la synchronisation d'un compte à levier (et le formulaire) viennent au lot 99. Rien n'est donc visible dans « Ajouter un courtier ».
2. **`VIGIE_IG_URL`** (le crochet de développement vers le faux serveur) vient aussi au lot 99, avec la connexion.
3. Les positions d'IG portent déjà le cours de leur marché (offre et demande) : le lot « cours » (102) ne servira qu'à les rafraîchir entre deux lectures de positions.
4. `docs/ig.md` : trois points de plus à confirmer sur le compte démo (9 à 11).

## Étape 9 — Lot 99 : IG dans Vigie (connexion, coffre, synchronisation, déconnexion)

Livré :
- **Catalogue et contrat** : `Connector::Ig` et une ligne `IG` (API officielle, famille `LEVERAGED`, cours en direct non, document fiscal non, liste de suivi non, source d'erreur `IG`). Un courtier à levier n'a pas de variante d'`Access` : `Connector::open` rend `None` pour lui (le contrat comptant ne change pas) et `sync/leverage.rs` écrit les tables `lev_*`.
- **Synchronisation** (`sync/leverage.rs`) : comptes, puis, un compte après l'autre, positions et historique ; **une transaction par compte** ; un compte qui échoue garde ce qu'il avait et les autres sont lus ; la connexion n'est datée que si tout a été lu. Au branchement, puis toutes les 30 minutes, ou sur « Synchroniser maintenant ». Historique : un an à la première lecture, puis une semaine avant la dernière opération connue.
- **Connexion** (`ig/link.rs`) : `login` (les identifiants ne sont gardés qu'après l'accord d'IG ; la connexion `ig` est créée alors), `resume` (au lancement, relit le coffre, ne demande rien), `logout`. Un refus d'IG à la reconnexion n'est pas retenté ; une panne de réseau l'est toutes les minutes.
- **Coffre** : `ig.apikey`, `ig.username`, `ig.password`, `ig.env` (`secrets::IgVault`), effacés par la déconnexion d'IG seule ; ceux de Trade Republic ne sont pas touchés, et inversement (test des clés).
- **`connection_logout(id)`** remplace `auth_logout` (supprimé) ; le menu de la carte l'appelle avec l'identifiant de la carte. **`ig_login`** est la commande du formulaire.
- **Formulaire** `src/ui/connexions/ig.ts` (clé d'API, identifiant, mot de passe, environnement Démo/Réel, texte d'aide du plan) et une ligne dans `formulaires.ts` ; `ConnectionForm` reçoit un `show()` facultatif (un formulaire qui ne suit pas une session s'ouvre quand on le demande). La clé et le mot de passe quittent les champs dès l'envoi.
- **Carte** : comptes (« Spread betting », « CFD »), capital quand tous les comptes sont en euros et lus.
- **`VIGIE_IG_URL`** (développement + `VIGIE_DATA_DIR`, adresse de cette machine seulement) et un lanceur du faux serveur (`cargo test serve_the_fake_ig_for_a_trial -- --ignored`) : voir `docs/ig.md`.
- Banc d'essai d'écran `scripts/etape9.html` (cœur simulé, aucune donnée réelle) : `#ajout`, `#connecte`, `#deconnecte`, `#panne`.

Vérifié (26 tests de plus, **506 en tout, tous passent**, photographie identique et jamais réenregistrée, `fmt`, `clippy --all-targets -D warnings` et `tsc` propres) :
- Une lecture copie 2 comptes, leurs soldes (capital = fonds + gains en cours, la marge n'est pas ajoutée), leurs positions, leurs opérations (identifiants préfixés par le compte, devise du compte) ; relue, elle n'écrit pas les opérations deux fois et remplace les positions ; un compte qui échoue garde ses données datées de la lecture d'avant ; une liste de comptes refusée n'écrit rien et le dit sans clé ni mot de passe dans le journal ; ce que la version ne sait pas lire est dit sous `APP`/`levier` sans faire passer la carte en panne.
- Connexion : identifiants gardés et connexion créée après l'accord d'IG, **une seule ouverture de session** (celle du formulaire sert à la lecture) ; refus : rien gardé, rien créé, aucun secret dans le message ni le journal ; champ vide dit avant tout envoi ; déconnexion : coffre vidé, données gardées ; reprise au lancement avec le coffre ; coffre vide : rien ne part ; refus à la reprise : une tentative, identifiants gardés ; réseau absent puis revenu : reconnexion seule ; changement d'environnement : comptes de l'autre environnement oubliés.
- Carte : capital (jamais l'exposition), pas de valeur si un compte n'est pas en euros ou pas encore lu, « Déconnecté » avec données gardées, IG n'est plus proposé une fois sa carte là, panne d'IG vs simple note.
- Banc d'essai (navigateur) : le formulaire s'ouvre depuis « Ajouter », montre l'erreur d'un refus, vide les champs secrets ; la carte d'IG s'affiche à côté de Trade Republic ; « Se déconnecter » appelle `connection_logout` avec `ig`.
- Aucun vrai identifiant, aucun vrai compte : tout passe par le faux serveur et un coffre en mémoire (les tests ne touchent jamais le vrai coffre).

Écarts au plan :
1. **Pas de commande de contrôle en lecture seule** (le lot 99 l'envisageait dans `docs/ig.md`) : la première connexion au compte démo est le contrôle, et une réponse illisible s'écrit au journal avec le nom du champ. Une commande à part aurait été un second chemin de lecture à garder en lecture seule.
2. **La carte ne montre pas encore « gains en cours » ni le levier** : ce sont les écrans du lot 100. Le capital n'est donné que pour des comptes en euros (pas de conversion ici).
3. **Changer d'environnement efface les comptes lus de l'autre** (copie de ce que dit le courtier, relue à la prochaine connexion), pour ne jamais mêler un compte démo et un compte réel.
4. **Deux fichiers vides** (`src-tauri/src/CFD,` et `SPREADBET,`), nés d'une faute de commande au lot 97 et commités par erreur au lot 98, sont supprimés.
5. L'application affiche « Reconnexion… » pendant une panne de réseau à la reprise, comme Trade Republic ; elle ne retente pas un refus.

Pas vérifié : l'écran dans la vraie fenêtre Tauri (seulement le banc d'essai) ; tout ce qui concerne le vrai IG (liste « à confirmer » de `docs/ig.md`) ; la mise à niveau de la base réelle (lot 103).

## Étape 9 — Lot 100 : le calcul d'un compte à levier et ses écrans

Livré :
- **`domain/leverage.rs`** (fonctions pures) : gain en cours d'une position (achat au `bid`, vente à l'`offer`, taille du contrat), exposition (toujours positive), capital (fonds + gains en cours, la marge n'est pas ajoutée), levier (pas de ratio si le capital n'est pas positif), sommes d'un compte (inconnues, jamais fausses, si une position est dans une autre devise ou sans cours), contrôle des gains (demi-unité plus un pour cent).
- **Contrôle à chaque lecture** (`sync/leverage.rs`) : si le gain calculé par Vigie ne retombe pas sur celui d'IG, une ligne `APP` / `levier` le dit (compte et deux montants), sans bloquer ni faire passer la carte en panne. Rien n'est dit quand les positions ne peuvent pas être sommées.
- **`views/leverage.rs`** et la commande `leverage_view(connexion)` : par compte, capital, gains en cours, marge, disponible, exposition, levier, « les gains retombent-ils » et les positions (nom du marché, sens, taille, niveau d'ouverture, cours de clôture, gain).
- **Carte** : le capital et « gains en cours : … » (`runningGain`), masqués en mode discret.
- **Détail sous la carte** (`src/ui/connexions/levier.ts`, bouton « Voir le détail », sur la capacité `LEVERAGED`, jamais sur le nom du courtier) : les six chiffres par compte, un mot sur ce qui n'est pas ton argent (« valeur des positions : ce n'est pas ton argent »), l'avertissement si les gains ne retombent pas, le tableau des positions. Mode discret : montants et tailles masqués.
- **Fiscalité** : « Les comptes à levier ne sont pas encore calculés ici. » dès qu'une connexion a un compte à levier (lu dans `connections_list`, capacité `LEVERAGED`). Les calculs fiscaux existants ne changent pas (les comptes à levier ne sont pas dans `accounts`).
- `docs/connecteurs.md` : « Ce que vaut un compte à levier ».

Vérifié (21 tests de plus, **527 en tout, tous passent**, photographie identique et jamais réenregistrée, `fmt`, `clippy --all-targets -D warnings`, `tsc` propres) :
- Calcul, sur des cas écrits à la main : achat et vente gagnants et perdants, taille du contrat, taille nulle (gain 0), cours absent ou nul (pas de gain), autre devise (pas de somme), capital négatif (pas de levier), un compte sans position (exposition et levier nuls), le contrôle qui tolère un arrondi et refuse un facteur oublié.
- Vues : capital, exposition et levier séparés (`capital ≠ exposition`), compte pas encore lu, positions non sommables, marché sans cours, chaque connexion ne voit que ses comptes, noms de champs attendus par l'écran ; carte : capital et gains en cours, rien en mode discret ou hors euro.
- Synchronisation : un écart de gain est dit (une ligne, `APP`/`levier`) et la lecture reste complète ; une autre devise ne dit rien.
- Banc d'essai (navigateur, chiffres inventés) : « Voir le détail », les six chiffres, le tableau, le mode discret (tout masqué, y compris les tailles), la phrase de la Fiscalité.

Écarts au plan :
1. **Les échantillons d'IG sont rendus cohérents** : `profitLoss` du premier compte passe de −180,25 à +208,00 (ce que donnent ses deux positions), et le faux serveur rend les deux positions pour le premier compte, aucune pour le second. Sans cela le contrôle du gain aurait (à raison) signalé un écart dans chaque test. Les chiffres des tests suivent.
2. **Pas de marge par position** : IG ne la rend pas dans la lecture des positions (la marge se déduirait d'un facteur de marge par marché, qui demanderait d'autres appels). Le détail donne la marge **du compte**. Un point de plus à confirmer au lot 103 : l'API donne-t-elle ce facteur sans appel supplémentaire ?
3. **Pas d'écran « Positions » séparé** : l'application n'en a pas (les positions comptant se lisent dans Marchés et Bilan, par ISIN). Le détail d'un compte à levier vit sous la carte de sa connexion. Les écrans de comptant ne changent pas.
4. **Fiscalité** : la phrase n'est posée que dans l'affichage « Page ». En affichage « Dashboard » (tuiles), elle n'est pas reprise : à regarder dans la vraie fenêtre.
5. **Exposition et gains d'un compte hors euro** : montrés dans la devise du compte, jamais convertis ; la valeur de la carte reste absente tant qu'un compte n'est pas en euros.

Pas vérifié : l'écran dans la vraie fenêtre Tauri ; la formule du gain sur un vrai marché d'IG (le contrôle à chaque lecture est fait pour ça) ; la phrase de la Fiscalité en affichage « Dashboard ».

## Étape 9 — Lot 101 : le total du haut et les onglets par courtier

Livré :
- **Total général** : le capital des comptes à levier en euros (lus au moins une fois) s'ajoute au total du haut ; leur gain du jour s'ajoute au gain général (et à « Aujourd'hui » de `Mes gains`). Jamais l'exposition. Gain d'un compte à levier = variation du capital depuis la dernière lecture de la veille (sinon la première du jour), moins dépôts et retraits (`views/leverage_day.rs`).
- **`byConnection`** dans `portfolio_summary` (seulement avec au moins deux connexions) : total, gain, pourcentage et lignes de chaque connexion ; **`DayCurves`** dans `day_curve` : la courbe du tout et celle de chaque connexion (courbe d'un compte à levier = ses lectures enregistrées).
- **`dayPanel.ts`** : rangée « Tous » + un onglet par connexion (noms lus dans `connections_list`, jamais de code de courtier), masquée à moins de deux connexions ; « Capital » pour une connexion à levier (capacité `LEVERAGED`), « Valeur » sinon ; les comptes à levier sont des lignes sans clic.
- Rien n'est ajouté tant qu'il n'y a pas de compte à levier : la sortie de `portfolio_summary` est identique (champs absents), la photographie ne bouge pas.

Vérifié (11 tests de plus, **538 en tout, tous passent**, photographie identique et jamais réenregistrée, `fmt`, `clippy --all-targets -D warnings`, `tsc` propres) :
- Somme des onglets = « Tous » au centime près, pour le total et le gain, et mêmes lignes ; somme des courbes des onglets = courbe de « Tous » à chaque instant ; un seul connexion : pas d'onglet, mais le capital d'un compte seul compte dans le total.
- Dépôt et retrait écartés du gain, première lecture du jour comme départ, rien lu = pas de jour, pourcentage absent si la base n'est pas positive ; lecture dans la base : compte en dollars écarté, compte jamais lu sans jour.
- Banc d'essai (chiffres inventés) : « 2 courtiers · à jour », total 53 958 € et gain +315,50 € ; onglets Tous / IG / Trade Republic ; l'onglet IG dit « Capital 12 708 € », +195,50 €, deux lignes de compte.

Écarts au plan :
1. **Périodes, courbe des jours, positions, icône de la barre des tâches, outils de Claude** : inchangés (comptes au comptant seulement), faute d'historique des comptes à levier. Seul « Aujourd'hui » est général.
2. **Le départ du jour d'un compte à levier** est la dernière lecture de la veille : sans lecture ce jour-là, le gain compte depuis la première lecture d'aujourd'hui, donc il est à 0 à la première synchronisation. À regarder sur le compte démo.
3. **Courbe du tout sans compte au comptant** : elle dépend encore de la connexion à Trade Republic (`day_curve` demande ses cours) ; un utilisateur IG seul n'aurait pas de courbe du haut. L'onglet IG a la sienne.
4. **Vérifié au banc seulement** : pas dans la vraie fenêtre Tauri.

## Étape 9 — Lot 102 : les cours à la minute

Livré :
- **`refresh_prices`** (`sync/leverage.rs`) : une fois par minute, un appel groupé `GET /markets` pour tous les marchés des positions ouvertes (50 par appel au plus) et un `GET /accounts` ; écrits ensemble (cours, nouvelle ligne `lev_balances`, `data_as_of`). Deux appels par minute au plus, aucun sans position. Aucun appel nouveau dans la liste autorisée : `/markets` et `/accounts` y étaient déjà (test de lecture seule inchangé).
- **La boucle** (`run`) : la lecture complète (30 min ou sur demande) ne change pas ; un `Pace` regroupe les délais (lecture, cours, écart entre deux lectures complètes, nouvel essai de connexion) pour que les tests les raccourcissent.
- **Fonds ou marge changés** (position ouverte/fermée, dépôt, frais) : rien n'est écrit, une lecture complète est demandée, au plus une toutes les 5 minutes.
- **Un marché sans cours** garde le dernier connu ; un appel en échec laisse ce qui était là et s'écrit au journal (`IG` / `prices` ou `accounts`).
- **Lectures de la minute** amincies au-delà de 3 jours (une par jour).
- **Écran** : la barre du haut se redessine à chaque changement de l'état des connexions (`onConnectionsView`), donc à chaque rafraîchissement d'IG.

Vérifié (9 tests de plus, **547 en tout, tous passent**, photographie identique et jamais réenregistrée, `fmt`, `clippy --all-targets -D warnings`, `tsc` propres) :
- Un rafraîchissement écrit les cours et les chiffres ensemble, avec exactement un appel `/markets` et un appel `/accounts` ; le gain calculé retombe sur celui du compte après lui (`gainsAgree`) ; rien n'est appelé sans position.
- Fonds changés : rien n'est écrit. Marché sans cours : dernier cours gardé. Panne : journal, rien de perdu.
- La connexion tourne : après la première lecture, des rafraîchissements sans lecture complète ; quand les fonds bougent, une lecture complète suit (après l'écart minimal).
- Amincissement des lectures et liste des marchés détenus (une fois chacun, sans mélanger les connexions).

Écarts au plan :
1. **Les chiffres des comptes sont aussi rafraîchis**, pas seulement les cours : sans cela le gain calculé à la minute ne retomberait plus sur le gain du compte (lu à la demi-heure), et le contrôle du lot 100 donnerait un faux avertissement. Un appel de plus par minute (deux au total).
2. **Pas de pause hors des heures de marché** : IG est ouvert presque en continu ; deux appels par minute restent loin du quota. À revoir si l'essai sur ton compte démo montre un refus.
3. **Vérifié sur le serveur fictif seulement** ; le délai réel des cours d'IG (`delayTime`) et le comportement des marchés fermés sont à regarder sur ton compte démo.

## Étape 9 — Lot 103 : livraison, cible 0.12.0

Versions à 0.12.0 : `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`. `NOUVEAUTES.md` : section 0.12.0, avec la phrase sur la base qui passe à une nouvelle version (SQLite v10 : une Vigie plus ancienne ne pourra plus l'ouvrir).

Livré :
- **Photographie d'IG** (`photographie_d_ig`, réponses dans `tests/photographie/attendu-ig/`, **à côté** de l'ancienne : `attendu/` n'a pas bougé, jamais réenregistrée). Elle monte la base figée avec une connexion IG lue sur le serveur fictif : une lecture la veille au soir, deux rafraîchissements dans la journée. Elle fixe la carte (`connexions`), le compte et ses positions (`levier-ig`), le résumé général avec ses onglets par connexion (`resume-ALL`), le résumé CTO sans IG (`resume-CTO`, qui prouve que rien d'IG ne fuit dans un autre périmètre) et la courbe du jour (`courbe-du-jour`). `Shots` reçoit un dossier en paramètre ; son comportement pour l'ancienne photographie est inchangé.
- **Recette d'écran** : `docs/captures/etape9/` (dix captures du banc d'essai, cœur simulé, **chiffres inventés, aucun identifiant ni donnée réelle**) : IG proposé, formulaire, refus d'IG (message du D12), carte connectée, comptes et positions, barre du haut à deux courtiers avec le détail du jour, onglet IG en mode discret, onglet IG en thème clair, IG déconnecté alors que Trade Republic reste à jour, fenêtre étroite.
- **Mesures** : `mesures.md`, section lot 103, avec `mesures_etape9` (connexions, vue du levier, résumé avec IG).
- **L'essai réel** : `docs/ig.md` § « L'essai sur ton compte démo, puis réel » (la marche à suivre), et trois points de plus à confirmer (12 à 14, venus des lots 100 à 102).

Mise à niveau 0.11.0 → 0.12.0 : la v10 est purement additive (six tables, aucune table existante touchée). Vérifiée par les tests de la migration (lot 97, repassés dans les 548) : toutes les tables de la base figée passée en v9 ont la même structure et les mêmes lignes après la v10, les six nouvelles sont vides, une seconde ouverture ne change rien, une migration qui échoue en route laisse la base en v9, une base v11 est refusée. **Je n'ai pas lancé la fenêtre native sur une base de démonstration cette fois** : la 0.12.0 ne s'essaie pas sur ta vraie base avant publication (une base v10 est refusée par la 0.11.0 installée).

Qualité, sur `main` après les lots 96 à 102 et la bascule de version : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `npx tsc --noEmit` propres ; `cargo test` : **548 passés, 10 ignorés** (les mesures et la base de démonstration), 0 échec ; `photographie_des_ecrans` identique à chaque lot ; liste autorisée de Trade Republic et de `tr/read_only.rs` inchangées ; la liste d'IG ne compte que des `GET`, `POST /session` et `PUT /session` (test de lecture seule).

Mesures : sur ce poste, qui n'était pas au repos ce jour-là, les chiffres du lot 95 ne se retrouvent pas, même avec le code de la 0.11.0 ; remesurée le même jour, la 0.12.0 n'a pas d'écart systématique (voir `mesures.md`). Le plafond de `connections_list` à deux connexions (20 ms) est tenu : 9 ms.

Écarts au plan :
1. **Pas d'installeur construit** (`npx tauri build`) ni de signature : ce n'était pas demandé par PLAN-9 et la clé de signature est la tienne. La publication (tag, poussée, version GitHub) reste à toi.
2. **Mesures bruitées** (ci-dessus) : à refaire sur une machine au repos si tu veux des écarts nets.
3. **Captures du banc d'essai, pas de la fenêtre Tauri** : le cœur est simulé (`mockIPC`).
4. **Marge par position non montrée** (lot 100, écart 2), reprise dans le point 12 de `docs/ig.md`.

### Ce qui reste à toi

- L'essai sur ton compte **démo** IG puis **réel** (`docs/ig.md`), et la lecture des points 1 à 14 « à confirmer ».
- La décision de publier la 0.12.0 (tag, poussée, version GitHub). Aucune n'a été faite : `main` porte 8 commits locaux de l'étape 9 (96 à 103), plus ceux de l'étape 8.
- Si l'essai contredit une hypothèse de `docs/ig.md` (format des montants, formule du gain, session v2 ou v3), la correction va dans le code et les échantillons inventés, jamais dans une copie d'une vraie réponse.

## Refonte « Mes courtiers » (après la 0.12.0)

Décidée avec la maquette `maquettes/courtiers.html` : on ne mélange rien, un courtier à la fois.

- **Page de Trade Republic = Vigie comme avant** : un courtier de comptes comptant (famille CASH) ouvre toutes les pages d'avant (Marchés, Bilan, Fiscalité, Actualités, Projection, fiche, barre complète, total, gain du jour). Un courtier à levier (IG) ouvre son seul espace, avec une barre réduite (`.barre-courtiers`, `ui/views.ts` : `forBroker`). La page où on a laissé Trade Republic est retrouvée quand on le rechoisit. Les écrans suivent les capacités, jamais le nom du courtier.
- **Rien ne se mélange** : le **lot 101 est annulé** (`git revert`) : le capital et le gain du jour d'IG n'entrent plus dans le total du haut ni dans le détail du jour, il n'y a plus d'onglets par connexion (`views/leverage_day.rs`, `by_connection`, `DayCurves` partis). Le total de Trade Republic est celui de Trade Republic. La photographie d'IG (`attendu-ig/`) est réenregistrée : `resume-ALL` et `courbe-du-jour` prouvent qu'IG n'y entre pas.
- **Tuile** : un clic sur le courtier ouvre la liste des courtiers connectés (état, comptes), un clic sur une ligne change d'espace, « ⋯ » déconnecte après confirmation (Vigie oublie les identifiants, **garde les données** : la ligne reste, « Déconnecté », avec « Se connecter »), « + Connecter un courtier » ouvre le dialogue.
- **Dialogue** : le choix du courtier (les courtiers déjà connectés sont grisés), puis son formulaire (`ui/connexions/*`, inchangé).
- **Espace d'un courtier** (`#vueCourtier`) : sa carte seule, et pour un compte à levier le détail des comptes, de la marge et des positions.
- **Miroir supprimé** : vue, commandes `mirror_get` / `mirror_compare`, calculs (`domain/mirror`, `cycles`, `compare`), huit réponses de la photographie. Seule `close_at` survit, dans `domain/closes.rs` (la perspective et le dollar s'en servent). L'ancien écran Connexions disparaît avec `connexionsView.ts`.
- **Tests** : 521 passés (548 avant : les tests du Miroir et ceux du lot 101 sont partis avec eux), photographie des autres écrans identique.
- **Essayé** : sur le banc d'essai (`scripts/etape9.html`, scénarios `vide`, `ajout`, `connecte`, `deconnecte`), pas encore dans la fenêtre native.

## Étape 11 — Lot 106 : la base et ses lectures, par connexion

Fait avant le lot 105, qui attend un export de l'utilisateur (PLAN-11 § 7). Migration v11 : `market_daily_close`, `file_imports`, `local_watchlist` ajoutées, vides ; `allocation_targets` reconstruite avec `connection_id` (les cibles existantes vont à `tr`). Aucune autre table ne change.

Toute lecture des positions ou des opérations demande maintenant à qui elles sont (`repo::Whose` : une connexion, ou `Every`). Les appelants passent encore `Every` ou `tr` : rien ne change à l'écran, le lot 107 leur donne le courtier choisi.

Vérifié : photographie identique ; sur la base figée, un XTB inventé qui détient le même titre ne change aucune des huit lectures de Trade Republic ; une connexion inconnue ne lit rien ; v10 vers v11 sans perte, échec en route sans effet, base v12 refusée.

## Étape 11 — Lot 107 : les pages d'un seul courtier

Chaque commande qui rend des chiffres personnels (36) reçoit la connexion de l'écran ; aucune ne lit plus « tous les comptes ». Restent communs : les données de marché, les alertes de cours, et la carte « Mes courtiers » qui additionne connexion par connexion.

- **À l'écran** : changer de courtier relit la page affichée, la liste, la courbe du jour, le graphique, et commence une nouvelle conversation avec Claude. Une réponse qui arrive après le changement est jetée et la question reposée (`readOf`, `api.ts`).
- **Un courtier à levier choisi (IG)** : ses pages à lui, comme avant ; l'icône et Claude parlent du dernier courtier comptant (`ui.courtierComptant`).
- **Séparés aussi** : la liste de suivi (locale pour un courtier dont Vigie ne lit pas la liste, D8), les cibles, les nouvelles déjà lues du tableau de bord, le brief du jour et les analyses de Claude (`ai_analyses.connection_id`, ajoutée à la v11 : ce qui existe est à `tr`), l'export fiscal (`fiscalite-xtb-2026.csv`).
- **Trouvé par le test** : l'écart de quantité aurait accusé Trade Republic pour un compte XTB ; il ne regarde plus que Trade Republic.

Vérifié : les photographies des écrans sont rejouées sur une base où un XTB inventé détient les mêmes titres, avec sa cible et sa liste : pas un octet ne change. Banc d'essai `scripts/etape11.html` (deux courtiers comptants, réponses de Trade Republic retardées de 1,5 s) : jamais un chiffre de l'un chez l'autre. `cargo fmt`, `clippy`, `tsc` propres ; 531 tests passés, 10 ignorés.

Limites :
1. L'alerte « prix de revient » d'un titre détenu chez deux courtiers est jugée sur le prix de revient des deux réunis : une alerte ne dit pas encore pour quel courtier elle est. Réglé au lot 110.
2. L'alerte sur le gain du jour du portefeuille porte sur le courtier affiché.
3. `the_connection_refreshes_every_minute_and_reads_whole_when_the_funds_move` (IG) a échoué une fois sur les passages de ce lot, puis réussi onze fois de suite : il dépend de délais de 60 à 250 ms, et ce lot ne touche pas à ce code.
4. Pas essayé dans la fenêtre native : une base v11 ne s'ouvrirait plus avec la 0.12.0 installée.

## Étape 11 — Lot 105 : un vrai export lu

Fait après les lots 106 et 107, à la réception du fichier. Le format est décrit dans `docs/xtb.md` ; des échantillons inventés dans `docs/xtb-samples/`, refabriqués par `scripts/xtb-echantillons.mjs`. Aucun code de l'app ne change.

Vérifié sur le vrai fichier, hors du dépôt : total des espèces, quantités et gains fermés se recoupent exactement. `complet.xlsx` passe les mêmes contrôles.

À confirmer : le chemin exact du menu d'export dans xStation, et un export de PEA (jamais vu).

## Étape 11 — Lot 108 : lire le fichier de XTB

`src/xtb/` transforme les octets du fichier en `Statement` : compte, période, opérations, positions, lignes de CFD laissées de côté. Fonctions pures : ni base, ni réseau, ni écriture. Rien ne l'appelle encore, l'import arrive au lot 110. XTB est au catalogue ; dans « Connecter un courtier », il apparaît grisé, « Pas encore disponible ».

- **Refusé en entier**, avec une phrase claire : fichier étranger, abîmé ou de plus de 20 Mo, colonne absente, achat ou vente non compris, identifiant en double, total différent de celui de XTB, compte dans une autre devise, catégorie de titre inconnue.
- **Gardé et signalé** : un type d'opération inconnu, une retenue sans dividende.
- **Nouvelle dépendance** : `calamine` 0.40 (MIT), prévue au plan.

Vérifié : les échantillons, et le vrai export lu hors du dépôt (test ignoré, `VIGIE_XTB_EXPORT`) : aucun type inconnu, quantités égales aux positions ouvertes.

Limites, à reprendre au lot 110 :
1. Sur un compte PEA, un versement devra devenir `PEA_DEPOSIT` : le fichier ne dit pas si le compte est un PEA.
2. Les frais américains et la taxe française sont comptés dans Frais, pas retirés du gain du titre.
3. Un export sans résumé des positions ne dit pas sa devise (`currency` vide) : l'aperçu devra le demander.

## Étape 11 — Lot 109 : associer les titres de XTB à leur ISIN

`src/xtb/matching.rs`. Rien ne l'appelle encore : l'écran et la commande arrivent au lot 110.

- **Dans l'ordre** (D4) : association déjà confirmée, titre que Vigie connaît sous ce symbole et cette place, recherche de Trade Republic par symbole, puis par nom pour ce qui reste. Sans Trade Republic connecté, les deux premières marchent ; le reste est à saisir.
- **Proposé** seulement si OpenFIGI cite le même symbole sur la même place, et s'il n'y a qu'un titre. Sinon, l'utilisateur choisit parmi les suggestions ou saisit l'ISIN. Une panne de recherche ou de contrôle ne produit jamais de proposition.
- **ISIN saisi** : clé de contrôle d'abord, sur l'ordinateur ; puis OpenFIGI dit « correspond », « autre symbole » avec le vrai nom, ou « inconnu ».
- **Fiche minimale** (nom et nature) pour un titre que Vigie ne connaît pas ; une fiche déjà là n'est jamais réécrite.
- **Ce qui part sur internet** : symboles et noms vers Trade Republic, ISIN vers OpenFIGI. Ni quantité, ni montant, ni compte.

**Précision apportée à D4** : XTB renomme certains symboles et garde des titres sortis de la cote. Exiger la correspondance bloquerait alors tout l'import. « Autre symbole » et « inconnu » demanderont donc une confirmation à part, avec le nom affiché, au lieu d'un refus. Une clé de contrôle fausse reste refusée.

Vérifié : tests avec de fausses réponses ; vrai appel à OpenFIGI sur quatre ISIN publics (test ignoré). OpenFIGI classe les ETF de Xetra sous `GR` et non `GY`, comme les actions : les deux codes sont acceptés.

Pas essayé : la vraie recherche de Trade Republic, qui demande la session de l'utilisateur. On ne sait donc pas encore combien de ses titres seront préremplis.

Remarqué, pas touché : `market/resolver.rs` ne connaît que `GY`. Un ETF coté à Xetra sous le seul code `GR` prend donc une autre place pour son graphique.

## Étape 11 — Lot 110 : l'import dans Vigie

`src/xtb/import.rs`, `src/db/imports.rs`, `src/views/imports.rs`, `src/ui/connexions/xtb.ts`.

- **Aperçu** (`import_preview`) : ne touche pas la base et n'appelle personne. Compte, période, opérations nouvelles et déjà connues, titres, CFD laissés de côté, types inconnus, écarts. La recherche des ISIN vient après, à part (`import_titles`).
- **Ajout** (`import_commit`) : une seule transaction ; un refus n'écrit rien. Le fichier est renvoyé et relu à chaque étape. Ni lui ni son nom ne sont gardés dans la base, seulement son empreinte, sa période et la date.
- **Même fichier deux fois** : zéro opération ajoutée. **Fichier plus ancien** : il n'efface rien et ne ramène ni ses positions ni sa date. **Opération connue mais différente** : rien n'est importé.
- **Retrait** : comptes, opérations, positions et fichiers de XTB. Restent la liste de suivi, les cibles, les analyses et les ISIN confirmés.
- **PEA** : les versements comptent dans les versements du PEA.
- **Bandeau** sous la barre : date du fichier, orange après 30 jours, « Importer la suite ». Aussi dans le menu des courtiers (« Au 21 déc. »).
- **Alerte sur le prix de revient** : jugée courtier par courtier ; un seul suffit à la déclencher, et il est nommé si le titre est détenu chez plusieurs. L'alerte reste unique : après son déclenchement, elle attend que tous les courtiers soient revenus sous le seuil.

Choix faits en route :

1. Un fichier dont la période s'arrête plus d'un jour avant l'export est refusé : ses positions sont celles du jour de l'export et ne correspondraient pas aux opérations.
2. Un écart de quantités est un avertissement, pas un refus (« Ajouter quand même »).
3. Changer l'ISIN d'un symbole qui a déjà des opérations est refusé : son historique serait coupé en deux. Il faut retirer XTB, puis réimporter.
4. `dragDropEnabled: false` dans la fenêtre : sans lui, la page ne reçoit pas le fichier déposé. Un fichier lâché à côté de la zone est ignoré.
5. La migration v11, pas encore publiée, gagne `file_imports.positions_at`.

Corrigé en passant : au démarrage, le bouton des courtiers pouvait afficher le premier courtier au lieu du dernier choisi, si les connexions arrivaient avant les réglages.

Vérifié : tests ; vrai export de l'utilisateur importé dans une base en mémoire, avec des ISIN inventés (359 opérations, aucun écart, second import à zéro) ; écran complet dans un navigateur avec un cœur simulé (`scripts/etape11-import.html`).

Pas essayé : la vraie fenêtre de Vigie (dont le glisser-déposer), la vraie recherche de Trade Republic, un export de PEA.

Un titre détenu chez XTB seulement n'avait pas encore de cours Yahoo : réglé au lot 111.

## Screener (après la 0.12.0)

Décidé avec la maquette `maquettes/screener.html`, version C (le classement).

- **Données** : `market/screener.rs` lit 15 places, une à la fois, et les garde un jour dans `market_documents` (sujet `screener`, sans migration). Une place qui échoue garde ses anciens chiffres. Environ 8 s pour tout lire.
- **Une société, une ligne** : regroupée par nom ou par chiffres identiques ; la ligne européenne l'emporte dès 10 % des échanges de l'américaine.
- **Notes** : `domain/screener.rs` (seuils dans `marks`). Un chiffre absent vaut « non communiqué », pas « faible » ; il ne passe pas un critère indispensable.
- **Vocabulaire** : titre simple, puis le ratio et le seuil « fort » dans l'en-tête, le chiffre brut dans la case ; la phrase simple est dans la fiche. Les seuils sont écrits deux fois : `marks` (Rust) et `CRITERIA` (`screenerView.ts`), à changer ensemble.
- **Écarts à la maquette** : pas de filtre « Éligible au PEA » (Yahoo ne donne pas le siège), remplacé par le lieu de cotation ; rentabilité et croissance jugées sur les 12 derniers mois, sans régularité sur 5 ans ; « Chercher ce titre » ouvre la recherche de Vigie, faute d'ISIN.
- **Seuils des sociétés** : plus de 1 Md€ en Europe (à peu près, hors euro), plus de 5 Md$ aux États-Unis.
- **Essayé** : sur un banc d'essai avec les vraies réponses de Yahoo, pas encore dans la fenêtre native.

## Étape 12 — Lots 114 à 118 : un onglet par courtier

Fait : deux rangées en haut (les onglets, puis le courtier ouvert à sa couleur), menu, ordre, états, bandeau, reprise de la page quittée, premier lancement. Référence : `maquettes/onglets.html`. Captures : `docs/captures/etape12/` (chiffres inventés).

Vérifié dans un navigateur avec un cœur simulé (`scripts/etape12.html`), pas dans la fenêtre de Vigie :
- mêmes dimensions que la maquette à 1600 px, au pixel près, page Marchés comprise (seule différence : l'onglet Screener en plus) ; écran relu à 1440, 1280 et 1200 px, en sombre ou en clair ;
- 0, 1, 3 et 8 courtiers ; chaque état ; ordre et onglet gardés après rechargement ; retrait du dernier courtier ;
- réponses retardées en changeant vite d'onglet : jamais le chiffre d'un courtier chez un autre ;
- alertes, réglages, Claude, « Mes gains » en fenêtre étroite, plein écran, dialogue d'ajout, mode discret.

À essayer par toi, sur une copie de ta base (`VIGIE_DATA_DIR`) :
1. Le gain du jour de chaque onglet face à celui de l'ancienne version.
2. Ctrl+Tab dans la vraie fenêtre. S'il ne répond pas, Ctrl+Page suivante et Ctrl+Page précédente font la même chose.
3. Faire glisser un onglet à la souris.

Choix faits en route :
1. Ctrl+1, 2, 3… suivent l'ordre des pages visibles : le Screener n'existant pas partout, un numéro fixe aurait laissé un trou.
2. Recherche et Ctrl+K sont masqués sur un courtier à levier : ils ouvrent des titres au comptant.
3. Un clic sur une alerte depuis IG ouvre le dernier courtier au comptant.
4. En revenant chez un courtier qui montrait une fiche, on retrouve la page d'où elle venait, pas la fiche.
5. Avec plusieurs comptes à levier de devises différentes, l'en-tête affiche « — » : rien n'est converti.
6. Pendant le changement de courtier, le titre du précédent est caché (4 s au plus), pour ne jamais rester sous le mauvais onglet.
7. Corrigé en passant : Vigie ouverte sur IG dessinait le graphique de Trade Republic écrasé au premier passage.

Reste ouvert : les textes « Trade Republic » écrits en dur s'affichent encore chez XTB (sous le graphique, dans la fiche, la fiscalité et ses exports). C'est le lot 112 de PLAN-11.

## Étape 11 — Lot 111 : les cours sans Trade Republic

`sync/quotes.rs` : une boucle à part, lancée avec Vigie. Elle lit les cours des titres détenus, suivis ou sous alerte toutes les 5 minutes, fenêtre visible, et ne fait rien sans compte XTB. Les clôtures vont dans `market_daily_close`, en euros ; `tr_daily_close` n'est jamais écrit par XTB.

- **Chaque courtier garde ses prix** : un titre détenu des deux côtés vaut le prix Trade Republic chez l'un et le cours Yahoo chez l'autre. La fin de la session Trade Republic n'efface que ses prix.
- **Place** : en euros d'abord, puis les autres, converties au taux de la BCE du jour. Une place dont les clôtures s'éloignent des prix payés (rapport hors de 0,7 à 1,43 pour plus de la moitié des opérations) est refusée. Deux places ne se mélangent jamais.
- **Division d'actions** : Yahoo divise les anciennes clôtures ; Vigie les rend telles qu'elles étaient cotées, car les opérations comptent les actions de l'époque.
- **BCE** : fichiers `eurofxref-hist`. L'autre service de la BCE, par devise et période, a répondu en 20 à 50 secondes à l'essai.
- **Yahoo en panne** : les dernières clôtures restent, annoncées comme telles, et la recherche reprend au tour suivant.
- **Titre sans aucun cours** : « — » sur sa ligne. Dans les totaux, il compte au dernier prix payé, et Vigie écrit « 1 titre sans cours ».

Choix faits seul, à confirmer :

1. Compter un titre sans cours au dernier prix payé. Le compter à zéro ferait apparaître une perte qui n'existe pas.
2. Avant la première clôture connue, les prix payés servent de clôtures : sinon la vente d'un titre sorti de la cote passerait pour un gain.
3. Une alerte sur un titre détenu chez les deux est jugée sur le prix en temps réel de Trade Republic quand il y en a un.

Vérifié : place en dollars, en pence, jour férié, division, Yahoo en panne, Trade Republic déconnecté ; photographies identiques. Vrais services interrogés avec quatre titres publics et des opérations inventées. Banc d'essai `scripts/etape11-import.html#sanscours`.

Pas essayé : la vraie fenêtre de Vigie avec le vrai export. Les courbes n'ont été vues qu'avec de fausses données.

## Étape 11 — Lot 112 : les textes

Les textes nomment le courtier affiché et la vraie source des prix (« cours Yahoo, différés » chez XTB) : graphique, fiche, fiscalité et ses rapports, recherche, briefing, export. Chez Trade Republic, rien ne change à l'écran.

Choix faits seul, à confirmer :

1. Les instructions envoyées à Claude ne nomment plus aucun courtier ; `PLAN-2.md`, qui les cite mot pour mot, suit.
2. La recherche de titres, et la recherche des ISIN à l'import, nomment toujours Trade Republic : c'est bien lui qui répond.
3. Versements passés et date d'ouverture du PEA : chaque courtier a les siens. Ils étaient communs, ce qui aurait compté ceux de Trade Republic dans un PEA XTB.

Vérifié : tests ; banc `scripts/etape12.html` (`#xtbseul`, puis deux courtiers), avec de fausses données. Pas essayé : la vraie fenêtre de Vigie, les rapports imprimés.

## Étape 11 — Pas de Projection chez XTB

Demandé par l'utilisateur : XTB n'a ni l'onglet Projection ni sa commande dans la recherche. Une tuile « Projection » posée sur un tableau de bord y affiche « Pas de projection chez XTB ». Les autres courtiers gardent la page.

## Étape 11 — Lot 113 : la livraison de XTB

Photographie XTB (`tests/photographie/attendu-xtb/`), captures (`docs/captures/etape11/`), mesures, `connecteurs.md`. Les notes de version et le numéro étaient déjà dans la 0.14.0 (le plan disait 0.13.0).

Choix faits seul, à confirmer :

1. La photographie fige les chiffres de XTB tels qu'ils sortent aujourd'hui sur l'échantillon inventé `complet.xlsx` : elle signale un changement, elle ne prouve pas qu'ils sont justes.
2. Les captures viennent du navigateur avec un cœur simulé et des chiffres inventés.

Pas essayé : la vraie fenêtre de Vigie avec ton vrai export.

## XTB : TradingView pour trouver les ISIN (22 décembre 2026)

- **Pourquoi** : sans Trade Republic connecté, aucun titre nouveau n'était trouvé.
- **Ce qui change** : chaque symbole est aussi cherché chez TradingView. La règle ne change pas : un ISIN n'est **proposé** que si OpenFIGI cite le même symbole sur la même place.
- **Symboles renommés par XTB** (`SE1.US`) : cherchés aussi sans le chiffre ; le titre est dans la liste, à choisir puis à confirmer.
- **Ce qui part sur internet** : symboles et noms vers TradingView aussi. Ni quantité, ni montant, ni compte.
- **Limite** : ce n'est pas une interface publiée par TradingView ; elle peut changer ou refuser sans prévenir.
- **Recherche (Ctrl K) d'un courtier sans catalogue** (XTB) : elle porte sur les actions et ETF de toutes les places, chez TradingView, et non plus sur ceux de Trade Republic. Ce qui est tapé part vers TradingView. Un titre trouvé peut être ouvert et suivi ; son cours en haut n'apparaît qu'une fois suivi.

## IG : la page Positions avec son graphique (24 décembre 2026)

Lots 120 et 121 de PLAN-12 : IG reprend l'écran « Marchés » (liste, graphique, colonne de droite).

Choix faits seul, à confirmer :

1. Une ligne par **position** : deux positions sur le même marché ne sont pas réunies, et deux comptes ne sont jamais additionnés.
2. La colonne de droite n'a pas de courbe du capital, et la liste n'a pas de petite courbe du jour : la seconde coûterait du quota d'historique d'IG.
3. Les bougies sont au **milieu** entre le cours d'achat et le cours de vente. Elles sont relues au plus une fois par minute à 1 minute, une fois par jour à partir du jour, et pas du tout quand le marché est fermé depuis moins d'une heure.
4. La base gagne, en plus de ce que le plan prévoyait, la variation du jour d'un marché (`lev_prices.day_change`).
5. Les dessins du graphique sont gardés par marché, pas par position.
6. Publié en 0.14.4 (le numéro choisi par toi), avec la section correspondante de `NOUVEAUTES.md`.

Pas faits : les pages Marge, Frais de nuit et Actualités d'IG (lots 122 et 123).

Vérifié : tests du cœur ; banc `scripts/etape12.html` (IG, `#deux`, plein écran, mode discret, fenêtre étroite, aller et retour entre les courtiers) avec des données inventées. Pas essayé : la vraie fenêtre de Vigie, et le vrai IG (points 16 et 17 de `ig.md`).

## Étape 14 — Lots 138 à 145 : l'assurance vie Linxea (25 décembre 2026)

Plan : `PLAN-14.md`. Publié en 0.14.5, à la demande de l'utilisateur.

À faire par toi, en premier :

1. **Essayer sur une copie de ta base** (`VIGIE_DATA_DIR`) : la base passe au format 13, et la Vigie installée (0.14.4) ne pourrait plus ouvrir la vraie.
2. Déposer ton export, puis comparer la valeur et le gain à ton espace Linxea.

Choix faits seul, à confirmer :

1. La couleur de l'onglet (`#1f8a80`) et ses initiales (LX) : Linxea n'a pas de logo dans Vigie.
2. Un cours n'est retenu que s'il est à **1 %** près de la valeur de part, **le même jour**. Si Yahoo n'a pas de clôture ce jour-là (cela arrive), Vigie essaie une autre place, sinon elle garde la valeur du relevé.
3. L'historique d'un support remonte à un an avant le premier relevé qui le contient.
4. Un relevé est dit ancien après 92 jours.
5. Avec un seul relevé, la courbe du contrat est remplacée par « Un seul relevé : la courbe commencera au prochain. »
6. Avec plusieurs contrats, la barre du haut les additionne ; Positions et Bilan les séparent.
7. Une quantité qui change d'un relevé à l'autre (D7) : Vigie montre celle du dernier relevé, sans afficher l'écart avec le précédent.
8. Le format 13 est pris par ce plan ; celui d'IBKR (PLAN-13) prendra le suivant.

Limites :

- Un fonds en euros, une SCPI ou deux contrats n'ont jamais été vus dans un vrai export : leurs échantillons sont inventés. Si la forme diffère, le fichier est refusé.
- Aucun fonds non coté n'a été suivi pour de vrai : la recherche de Yahoo a répondu pour des ETF, et rien pour le seul fonds essayé.

Vérifié : tests, photographies des autres courtiers identiques sans réenregistrement ; ton vrai export lu, ajouté et coté en mémoire, sans rien en garder ; banc `scripts/etape14.html` (ajout, refus, remplacement, relevé ancien, retrait, deux contrats, mode discret, clair et sombre, 1 200 px) avec des données inventées. Pas essayé : la vraie fenêtre de Vigie.

## IG : la page Marge (27 décembre 2026)

Fin du lot 122 de PLAN-12 (D14). Entre Positions et Historique : capital, marge utilisée et sa part du capital, disponible, exposition, perte si tous les marchés vont contre toi de 1, 2 et 5 %, exposition par marché. Un compte à la fois.

Choix faits seul, à confirmer :

1. La perte porte sur toute l'exposition : un achat et une vente ne se compensent pas. Les stops ne comptent pas, et la page le dit.
2. L'exposition est ajoutée en quatrième chiffre (la maquette en montre trois).
3. Deux positions d'un même marché font une seule barre.
4. Un marché sans cours ou une autre devise que celle du compte : pas de perte ni de barres, avec la raison écrite.
5. Ni numéro de version ni `NOUVEAUTES.md` : à faire à la publication.

Vérifié : tests du cœur (dont la photographie, inchangée), `tsc`, banc `scripts/etape12.html` (un et deux comptes, mode discret, 800 px) avec des données inventées. Pas essayé : la vraie fenêtre de Vigie, le vrai IG, le thème clair.

## Étape 15 — Lots 146 à 152 : le relevé de situation de Linxea (28 décembre 2026)

Plan : `PLAN-15.md`, validé avec sa maquette. Publié en 0.14.6, à la demande de l'utilisateur.

À faire par toi, en premier :

1. **Essayer sur une copie de ta base** (`VIGIE_DATA_DIR`) : la base passe au format 14, et la Vigie installée ne pourrait plus ouvrir la vraie.
2. Déposer ton Relevé de Situation, puis comparer les opérations et la valeur à ton espace Linxea.

Choix faits seul, à confirmer :

1. La répartition du contrat ne s'affiche que s'il y a au moins deux familles de supports.
2. Un libellé qui commence par « Versement » est un versement, « Arbitrage » un arbitrage, « Frais de gestion » des frais.
3. La date d'ouverture vient du fichier : la saisie à la main a disparu.
4. Un contrat ajouté par l'export Excel garde ses relevés, et demande le PDF pour le reste. Il est reconnu par son numéro, supposé écrit pareil dans les deux fichiers : sinon il apparaît deux fois, et « Retirer Linxea » remet à plat.

Limites : voir « Pas encore vu » dans `linxea.md`.

Vérifié : tests du cœur ; photographies des autres courtiers identiques sans réenregistrement ; ton vrai relevé lu, ajouté et coté en mémoire, sans rien en garder ; banc `scripts/etape15.html` (ajout, refus, Positions, Bilan, Opérations, contrat venu de l'Excel) avec des données inventées. Pas essayé : la vraie fenêtre de Vigie.

## Étape 17 — Lots 161 à 163 : le calculateur de marge d'IG, vue « Maintenant » (30 décembre 2026)

Plan : `PLAN-17.md`. Pas publié.

À faire par toi :

1. **Ouvrir la page Marge avec des positions ouvertes** et comparer la marge et les stops à l'écran d'IG. La relecture par la commande de contrôle (`ig.md`) dirait aussi si les gains et la marge calculés retombent sur ceux d'IG.
2. Fixer tes limites. Aucune n'est mise d'avance : les nombres en gris sont des exemples.

Choix faits seul, à confirmer :

1. Le tableau « 1, 2 et 5 % » et les barres d'exposition ont disparu, comme prévu au plan.
2. Trois onglets depuis les lots 163 bis et 164 (étape suivante).
3. Un compte avec une option à barrière n'a pas de calcul du risque : sa perte se limite à sa prime. La page le dit. Les types d'option sont reconnus d'après leurs noms dans l'API, jamais vus sur un vrai compte.
4. Le week-end est retiré de l'année rejouée, et la séance du jour aussi.

La base passe au format 15, puis 16 avec l'étape suivante : une Vigie plus ancienne ne pourra plus l'ouvrir. **Essayer sur une copie** (`VIGIE_DATA_DIR`) avant la publication. À écrire dans `NOUVEAUTES.md` ce jour-là.

Vérifié : tests du cœur, `clippy`, `tsc`, photographies des autres courtiers identiques, banc `scripts/etape12.html` (`#marge-tendu` et les autres cas) avec les réponses du vrai cœur sur des positions inventées, dans les deux thèmes, en mode discret, à 800, 1280 et 1600 px. Pas essayé : la vraie fenêtre de Vigie, le vrai IG avec des positions.

## Étape 17 — Lots 162 ter, 163 bis et 164 : Prévoir, Atelier, recherche d'un marché (30 décembre 2026)

Plan : `PLAN-17.md`. Pas publié. Base au format 16.

À faire par toi :

1. **Chercher un marché dans l'atelier avec le vrai IG**, puis comparer l'exposition et la marge affichées à celles du ticket d'ordre d'IG, sans l'envoyer. Pour un marché jamais détenu, la valeur d'un point vient des règles d'IG et n'a jamais été vérifiée.
2. Relire les crises et changer celles qui ne te conviennent pas.

Choix faits seul, à confirmer :

1. Dans une crise, le mouvement d'une devise est toujours compté contre toi.
2. Un seul mouvement par crise vient d'une vraie journée ; le « Rebond violent » n'en a aucun. Les autres sont marqués « hypothèse ». Seuls les types de marché que tu as sont montrés.
3. Un marché dans une autre devise que le compte ne peut pas être essayé, et la page le dit.
4. L'essai de l'atelier n'est pas gardé quand Vigie se ferme.
5. « Alléger au plus juste » ne retire pas la position ajoutée, seulement les tiennes.

Vérifié : tests du cœur, `clippy`, `tsc`, banc `scripts/etape12.html` (`#banc-calme`, `#banc-tendu`, `#banc-court`, `#banc-vide`) relié aux vrais calculs sur des positions inventées, dans les deux thèmes, en mode discret, à 800 et 1280 px. La lecture d'un marché est essayée sur le faux serveur. Pas essayé : la vraie fenêtre de Vigie, le vrai IG.
