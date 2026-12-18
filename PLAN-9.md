# Plan de construction, étape 9 : IG, un compte à levier par l’API officielle

Plan du 18 décembre 2026, **validé par l’utilisateur le même jour** (questions du § 8 tranchées). Point de départ : `main`, après `e99ce28`, Vigie 0.11.0, SQLite v9. Ce plan prolonge [PLAN.md](PLAN.md) à [PLAN-8.md](PLAN-8.md). Le dernier lot numéroté est le 95 (plus l’onglet Connexions).

Choix de l’utilisateur : le second courtier est **IG**, lu par **l’API officielle d’IG**, pour un compte **CFD ou spread betting** (famille `LEVERAGED`). L’import de relevé reste une étape à part.

Aujourd’hui, Vigie ne sait lire que Trade Republic, un courtier au comptant. À la fin de cette étape :

- IG apparaît dans « Ajouter un courtier » ; on s’y connecte avec une clé d’API, un identifiant et un mot de passe, et la carte IG vit à côté de celle de Trade Republic ;
- Vigie lit les comptes, les positions ouvertes et l’historique d’IG, sans jamais passer d’ordre ;
- un compte à levier se lit pour ce qu’il est : un capital, des gains ou pertes en cours, une marge, une exposition. Rien n’est présenté comme un portefeuille au comptant ;
- « Se déconnecter » marche pour chaque connexion (`connection_logout(id)`).

| Ordre | Chantier | Résultat vérifiable | Lots |
|---|---|---|---|
| 1 | Lire la référence d’IG, trancher les inconnues | Échantillons anonymisés, serveur IG fictif local, décisions D4 et D6 écrites | 96 |
| 2 | Le connecteur en lecture seule | Session, comptes, positions, opérations ; liste autorisée et test de lecture seule | 97 |
| 3 | Connexion dans Vigie | Catalogue, formulaire, secrets, `connection_logout(id)` | 98 |
| 4 | Le calcul d’un compte à levier | Capital, gains en cours, marge, exposition, levier ; écrans | 99 |
| 5 | Le total du haut par courtier | Total général du jour, détail avec un onglet par courtier | 100 |
| 6 | Les cours | Cours des marchés détenus, dans le budget de requêtes d’IG | 101 |
| 7 | Livraison | Photographie IG, recette, mesures, version 0.12.0 | 102 |

---

## 0. Règles pour l’exécutant

1. Reprendre les § 0 de PLAN-5 à PLAN-8 et la confidentialité de PLAN-3 § 2 : un commit local par lot « Lot N : titre », suivi dans `app/docs/a-valider.md`, `blocages.md` et `mesures.md`. Dépôt public : **aucune donnée personnelle, aucune clé d’API, aucun identifiant, y compris dans les échantillons et les captures.** Aucun envoi, tag ni publication. Ne pas modifier les plans antérieurs.
2. Tout se fait sur `main`, sans branche. La copie de travail doit être propre avant le lot 96.
3. **Les calculs existants ne changent pas.** `cargo test photographie` reste identique à chaque lot, sans réenregistrement. Le lot 102 **ajoute** une photographie IG à côté ; il ne modifie pas l’ancienne.
4. **Vigie reste en lecture seule vis-à-vis d’IG.** L’API d’IG sait passer des ordres : Vigie n’appelle jamais ces chemins. Les seuls appels permis sont des lectures (`GET`), l’ouverture de session (`POST /session`) et le choix du compte de la session (`PUT /session`, **autorisé par l’utilisateur le 18 décembre 2026**) : aucun des deux ne passe d’ordre ni ne modifie le compte. Un test de lecture seule du même genre que `tr/read_only.rs` le vérifie (§ 7.1).
5. Aucun nom de courtier dans le code des connexions, comme au PLAN-8 § 0.5. Seule exception pour IG : son formulaire `src/ui/connexions/ig.ts`, relié par `formulaires.ts`.
6. **Jamais de vrai compte ni de vrais identifiants pour l’exécutant.** Les essais passent par le serveur IG fictif (D9). L’essai réel, avec le compte démo puis le compte réel de l’utilisateur, lui revient au lot 102.
7. Chaque appel à IG respecte les quotas (D10). Aucune boucle sans pause.

## 1. Décisions de conception

- **D1 — API officielle, lecture par appels répétés.** L’API REST d’IG (`api.ig.com/gateway/deal`, clé dans l’en-tête `X-IG-API-KEY`). Pas de flux en continu (Lightstreamer) à cette étape : trop lourd pour ce que Vigie montre, et plus difficile à garder en lecture seule.
- **D2 — Session.** `POST /session` rend deux jetons (`CST` et `X-SECURITY-TOKEN`) qu’on rejoue sur chaque appel ; ils expirent et se renouvellent. Si la version simple échoue parce que le compte par défaut n’est pas un compte à levier, essayer la version 3 (jetons OAuth). Les deux sont à vérifier au lot 96 sur la référence officielle d’IG avant d’écrire du code.
- **D3 — Secrets.** Dans le coffre, sous `ig.apikey`, `ig.username`, `ig.password` et `ig.env` (`demo` ou `live`). Même règle que Trade Republic : jamais dans les journaux, jamais dans l’interface après saisie, effacés par « Se déconnecter et oublier mes identifiants ». Le choix `demo` envoie vers `demo-api.ig.com` : il permet à l’utilisateur d’essayer sans argent réel.
- **D4 — Identifier un instrument.** IG nomme un marché par son **`epic`** (un code propre à IG), pas par un ISIN. Or Vigie identifie ses instruments par ISIN. Le lot 96 tranche, avec des échantillons réels anonymisés : soit IG donne l’ISIN d’un marché, soit Vigie garde l’`epic` comme identifiant d’un instrument de la famille `LEVERAGED` (table `instrument_aliases` existante). **Pas de migration** sauf si c’est impossible autrement, auquel cas le lot 96 le justifie dans `a-valider.md` et s’arrête pour validation.
- **D5 — Ce que vaut un compte à levier.** Sa valeur n’est pas celle des positions (l’exposition) : c’est **le capital**, soit les fonds du compte plus les gains ou pertes en cours. Vigie montre trois choses séparées, jamais additionnées : le capital, l’exposition (somme des tailles × cours), le levier (exposition ÷ capital). **Le total du haut ajoute le capital d’IG, jamais son exposition** (confirmé par l’utilisateur le 18 décembre 2026).
- **D6 — Gains en cours.** Calculés en Rust à partir de ce que rend IG : niveau d’ouverture, taille, sens (achat ou vente), cours actuel, devise. Si IG rend directement le gain ou la perte d’une position, Vigie le lit et vérifie qu’il retombe sur son propre calcul. Le lot 96 dit lequel. Les frais de financement de nuit et les ajustements de dividendes sont des opérations du compte (`flow` à choisir parmi les valeurs existantes ou à ajouter à `classify.rs`, sans migration : `flow` est validé en Rust).
- **D7 — Fiscalité.** Aucun calcul fiscal pour les produits à levier à cette étape. L’écran Fiscalité ignore les comptes `LEVERAGED` et le dit une fois, calmement : « Les comptes à levier ne sont pas encore calculés ici. »
- **D8 — Sorties interdites.** Aucun ordre, aucune ouverture, modification ou fermeture de position, aucun ordre en attente. Jamais de `POST`, `PUT` ni `DELETE` sur les chemins de négociation. Pas de lecture de la liste de suivi d’IG à cette étape.
- **D9 — Les essais sans vrai compte.** Un petit serveur IG fictif, dans les tests (`ig/faux_serveur.rs`, compilé en test seulement), rejoue les échantillons du lot 96. En développement, `VIGIE_IG_URL` (lu seulement avec `VIGIE_DATA_DIR`, `#[cfg(debug_assertions)]`) fait pointer le connecteur vers lui. Les essais d’écran se font sur la base de démonstration, avec le coffre d’essai et ce serveur.
- **D10 — Quotas.** IG limite les appels de lecture (environ 60 par minute pour la clé, 30 par minute pour un compte, valeurs à relire sur la clé de l’utilisateur ; l’environnement démo est plus strict et varie). Le budget de Vigie est **10 appels par minute au plus** en régime normal, sur toute la connexion. Sur un refus pour quota, Vigie attend (délai croissant) et passe l’état à `FAILING` après la troisième tentative, sans insister.
- **D11 — `connection_logout(id)`.** Remplace `auth_logout` : une commande qui déconnecte la connexion donnée (efface ses secrets, garde ses données, état `DISCONNECTED`). `auth_logout` disparaît ; le menu de la carte appelle la nouvelle commande.
- **D13 — Le total du haut : général, puis un onglet par courtier.** Sans clic, la barre du haut montre le **total général** et le **gain général de la journée**, tous courtiers ensemble, comme aujourd’hui. Un clic ouvre le détail du jour (`src/ui/dayPanel.ts`), qui reçoit une rangée d’onglets : « Tous » (par défaut, le détail actuel) puis **un onglet par connexion**, nommé d’après la connexion (jamais d’après le code). Chaque onglet montre le total de cette connexion, son gain du jour, sa courbe et ses lignes, calculés sur ses seuls comptes. Les onglets se lisent dans `connections_list` : un courtier de plus donne un onglet de plus, sans toucher au code. Avec une seule connexion, la rangée n’apparaît pas. Pour un compte à levier, l’onglet dit « capital » et ses gains en cours, pas une valeur de lignes (D5). La somme des onglets égale « Tous », au centime près : un test le vérifie. Aucun calcul existant ne change.
- **D12 — Accès refusé.** L’API d’IG n’est pas offerte à tous les comptes ni dans tous les pays. Un refus à la connexion est dit simplement et sans accuser Vigie : « IG refuse l’accès à l’API pour ce compte. Vérifie ta clé d’API et son environnement (démo ou réel). »

## 2. Fichiers et interfaces

Chemins relatifs à `app/`.

| Zone | Fichiers |
|---|---|
| Client d’IG | Nouveau `src-tauri/src/ig/` : `mod.rs` (session, appels, quotas), `models.rs` (réponses), `read_only.rs` (test, § 7.1), `faux_serveur.rs` (tests). |
| Connecteur | Nouveau `src-tauri/src/broker/ig.rs` : `accounts`, `positions`, `operations` du contrat. Une variante `Connector::Ig` et `Access::Ig`. |
| Catalogue | `broker/catalogue.rs` : ligne `IG` (accès `OFFICIAL_API`, famille `LEVERAGED`, cours en direct non, document fiscal non, liste de suivi non), source d’erreur `IG` (`app_errors` n’a pas de liste SQL). |
| Calcul à levier | `domain/` : capital, gain en cours, marge, exposition, levier (fonctions pures, testées). `views/` : ce qu’il faut rendre aux écrans. |
| Déconnexion | `src-tauri/src/views/connexions.rs` : `connection_logout(id)`. `src/api.ts` et le menu de `connexionsView.ts`. |
| Formulaire | Nouveau `src/ui/connexions/ig.ts` : clé d’API, identifiant, mot de passe, environnement. Une ligne dans `formulaires.ts`. |
| Total du haut | `src/ui/dayPanel.ts` (onglets), `src-tauri/src/views/` (total et gain du jour par connexion), `src/api.ts`. |
| Écrans | Carte IG : capital, gain en cours, levier. Vue Positions : ligne « Exposition » et « Levier » pour un compte à levier. Fiscalité : phrase du D7. |
| Documentation | `docs/connecteurs.md` : colonne IG au catalogue, liste autorisée d’IG, ce que vaut un compte à levier. Nouveau `docs/ig-samples/` : réponses anonymisées. |

## 3. Base de données

Pas de migration (D4). `SCHEMA_VERSION` reste à 9, sauf cas expressément justifié et validé.

## 4. Sources de données

IG, en lecture, par `GET` : les comptes, les positions ouvertes, l’historique des opérations du compte (à relire sur la référence officielle d’IG au lot 96 : chemins, versions et pagination) et les détails d’un marché détenu. La liste autorisée est écrite dans `docs/connecteurs.md` et vérifiée par test comme celle de Trade Republic.

Les cours des marchés détenus (lot 101) viennent d’un appel groupé sur les `epic` détenus, pas d’un appel par marché, dans le budget du D10. Ils ne servent qu’aux gains en cours d’IG.

## 5. Écran et comportement

Les textes entre guillemets sont à reprendre tels quels. Vigie tutoie.

- **Carte IG** dans Connexions : mêmes étiquettes que les autres (« API officielle », « Levier »). La valeur affichée est le capital, avec en second la mention « gains en cours : … ». Le tableau « Ce que donne cette connexion » dit « Cours en direct : non » (cours à la minute, pas en direct).
- **Formulaire** : « Clé d’API », « Identifiant », « Mot de passe », « Environnement » (« Démo » ou « Réel »). Un texte d’aide : « La clé se crée dans les réglages de ton compte IG. Vigie ne fait que lire : elle ne passe jamais d’ordre. » Les messages d’erreur sont ceux du D12 et de PLAN-8 pour une coupure réseau.
- **Barre du haut** : l’indicateur dit « 2 courtiers · à jour ». Le total et le gain du jour sont **généraux** : ils comptent tous les courtiers, capital d’IG compris (D5). Un clic sur le gain du jour ouvre le détail du jour, avec un onglet par courtier (D13).
- **Positions d’IG** : sens (achat ou vente), taille, niveau d’ouverture, cours, gain en cours, marge. Jamais « valeur de la ligne » comme au comptant.
- **Sans IG connecté** : les chiffres d’IG sont ceux de la dernière synchronisation, datés, comme pour Trade Republic.

## 6. Ce qui ne change pas

Les chiffres de Trade Republic (photographie identique), le cycle de synchronisation de Trade Republic, la liste autorisée de Trade Republic, le schéma de la base, les écrans sans IG, tout ce que PLAN-8 a fixé sur l’ouverture sans connexion.

## 7. Vérifications dans `app/`

À chaque lot : `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` complet, photographie existante identique.

### 7.1 Tests Rust

- **Lecture seule d’IG** : le test lit `ig/` et compare ce qu’il envoie à la liste autorisée de `docs/connecteurs.md`. Un chemin ou une méthode nouveau fait échouer le test tant que la liste ne le dit pas. Aucun chemin de négociation.
- **Connecteur** : les échantillons du lot 96 donnent les comptes, positions et opérations attendus ; un type d’opération inconnu est classé `OTHER` et signalé.
- **Quotas** : au-delà de 10 appels par minute, Vigie attend ; un refus pour quota déclenche le délai croissant du D10.
- **Calcul à levier** : capital, gain en cours, exposition et levier sur des cas écrits à la main, achat et vente, devise différente de l’euro, taille nulle.
- **Secrets** : `ig.*` écrits à la connexion et effacés à la déconnexion ; rien dans les journaux.
- **Déconnexion** : `connection_logout("ig")` ne touche pas aux secrets de Trade Republic, et inversement.

- **Total par courtier** : sur la base figée avec deux connexions, la somme des totaux et des gains du jour des onglets égale « Tous » ; avec une seule connexion, « Tous » est identique à aujourd’hui (photographie).

### 7.2 Recette d’écran

Sur la base de démonstration, avec le coffre d’essai et le serveur IG fictif, captures sans aucune donnée réelle dans `app/docs/captures/etape9/` : carte IG connectée, formulaire et ses erreurs, positions d’un compte à levier, deux connexions dans la barre du haut, déconnexion de l’une sans toucher à l’autre, thème clair et sombre, mode discret, fenêtre étroite.

### 7.3 Mesures

Mêmes mesures que PLAN-8 § 7.3 (bilan, fiscalité, création d’une base vide, synchronisation rejouée) : écart inférieur à 10 % sur la référence du lot 95. En plus : `connections_list` avec deux connexions sous 20 ms.

## 8. Questions posées à l’utilisateur (toutes tranchées)

1. ~~Le total du haut~~ : **tranché**, il inclut le capital du compte IG (D5).
2. ~~Compte démo~~ : **oui**, l’utilisateur essaie d’abord avec un compte démo IG, avant son compte réel.
3. ~~Cours~~ : **oui**, une mise à jour à la minute suffit pour les gains en cours. Un flux en continu pourra venir plus tard.

## 9. Après cette étape

L’import de relevé (un second type de connexion, sans API), la suppression d’une connexion avec ses données (D9 de PLAN-8), puis Yahoo comme source de marché de secours (`marketLive`).
