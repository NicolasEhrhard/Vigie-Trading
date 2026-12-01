# Plan de construction, étape 3 : Vigie 0.3.0

Quatre changements :

1. **Migration** : le code part dans un nouveau dépôt **public**, sur le compte GitHub personnel de l'utilisateur, avec un historique neuf et sans aucune donnée personnelle.
2. **Mode discret** : une touche masque tous les montants en euros de l'utilisateur ; les pourcentages et les cours restent visibles.
3. **Export PDF** : un rapport imprimable du Bilan d'une année et de la Fiscalité d'une année.
4. **Mises à jour automatiques** : Vigie signale une nouvelle version, la télécharge, vérifie sa signature, l'installe et redémarre.

L'application ne passe **toujours aucun** ordre de bourse.

Plan rédigé le 2026-12-01. Il prolonge `PLAN.md` et `PLAN-2.md` : tout ce qui n'est pas modifié ici reste vrai. Les lots continuent la numérotation : de 23 à 29.
Il n'y a pas de maquette pour cette étape : les textes, les places et les styles sont décrits ici.

---

## 0. Règles pour l'exécutant : à lire avant tout

Les règles de `PLAN.md` § 0 et de `PLAN-2.md` § 0 s'appliquent, avec ces précisions :

1. **Dossiers** :
   - l'**ancien dépôt** est `C:\Users\<utilisateur>\Documents\GitHub\TradingPasView` (privé, il reste tel quel et n'est plus modifié après le lot 23) ;
   - le **nouveau dépôt** est `C:\Users\<utilisateur>\Documents\GitHub\Vigie-Trading` (créé au lot 23 sous le nom `Vigie`, puis renommé par l'utilisateur) ;
   - les lots 24 à 29 se font **uniquement** dans le nouveau dépôt, sur la branche `etape-3`.
2. **Suivre les lots 23 à 29 dans l'ordre**, un par un. Ne pas commencer un lot avant que le précédent soit terminé et commité.
3. **Ne rien ajouter** qui n'est pas écrit ici, ne rien renommer, ne rien « améliorer » en passant.
4. **Ne jamais modifier** `PLAN.md`, `PLAN-2.md`, `PLAN-3.md`, ni rien sous `maquettes/`.
5. **Fin de chaque lot** : vérifier un par un les critères « Terminé quand », lancer les vérifications (§ 6), puis `git add -A` et `git commit -m "Lot N : <titre du lot>"`.
6. **Jamais de `git push`**, de création de dépôt, de tag poussé ou de publication. Seul l'utilisateur pousse.
7. **Secrets** : la clé privée de signature des mises à jour (lot 28) et son mot de passe suivent les règles du PIN. L'exécutant ne les génère pas, ne les lit pas, ne les copie pas et ne les écrit nulle part. Seule la **clé publique** lui est donnée.
8. **Données personnelles** : à partir du lot 23, aucun fichier du nouveau dépôt ne doit contenir de donnée personnelle (§ 2). Cela vaut aussi pour ce que l'exécutant écrit dans `a-valider.md`, `blocages.md` et les messages de commit : jamais de montant réel, de titre détenu, de nom, d'e-mail ou de chemin contenant le nom d'utilisateur Windows.
9. **Textes à l'écran** : toujours avec `textContent` ou `document.createElement`, jamais `innerHTML`. C'est valable aussi pour les notes de version reçues d'Internet (lot 27).
10. **Fichier de retour** : `app/docs/a-valider.md`, une section `## Lot N` par lot, comme à l'étape 2.

### 0 bis. Présence de l'utilisateur

| Lot | L'utilisateur doit être là |
|---|---|
| 23 | **à la fin** : il relit le rapport de vérification, crée le dépôt GitHub et pousse (⛔ ARRÊT) |
| 24 à 27 | non : ces lots peuvent tourner sans lui, avec les règles de `PLAN-2.md` § 0 bis (points 1, 2, 6 et 7) |
| 28 | **au début** : il génère la clé de signature et donne la clé publique (⛔ ARRÊT) |
| 29 | **à la fin** : il pousse le tag de la première version publiée (⛔ ARRÊT) |

### 0 ter. Valeurs données par l'utilisateur

L'exécutant ne les invente jamais. Si une valeur manque au moment où un lot en a besoin : ⛔ s'arrêter et la demander.

| Nom dans ce plan | Valeur | Sert au |
|---|---|---|
| `{COMPTE}` | `NicolasEhrhard` | nom du compte GitHub personnel |
| `{DEPOT}` | `Vigie-Trading` | nom du nouveau dépôt public |
| `{NOM_PUBLIC}` | `Nicolas Ehrhard` | auteur des commits du nouveau dépôt |
| `{EMAIL_NOREPLY}` | `33448341+NicolasEhrhard@users.noreply.github.com` | e-mail des commits : l'adresse masquée que GitHub donne dans « Settings → Emails » |
| `{CLE_PUBLIQUE}` | (donnée au lot 28) | clé publique de signature |

---

## 1. Décisions déjà prises (ne pas les rediscuter)

| Sujet | Décision |
|---|---|
| Dépôt public | Nouveau dépôt `{COMPTE}/{DEPOT}` sur le compte personnel, **public**, avec un historique neuf : un seul commit de départ, sans l'historique de l'ancien dépôt. |
| Ancien dépôt | Reste privé sur le compte actuel, comme archive. Il n'est pas supprimé. |
| Données de test | Les relevés Trade Republic personnels sont remplacés par des relevés **fictifs de même forme**. Les relevés de données de marché publiques (fiches de titres, recherche, cours) sont gardés. |
| Licence | Aucune licence ajoutée : le code est visible mais « tous droits réservés ». L'utilisateur pourra en ajouter une plus tard. |
| Mode discret | Masque les montants **de l'utilisateur** (valeurs, gains, coûts, dividendes, impôts, quantités détenues). Les cours, les prix de revient unitaires et les pourcentages restent visibles. Touche `D`. Le choix est retrouvé au redémarrage. |
| Export PDF | Par l'impression du système (« Enregistrer au format PDF » de Windows) d'une page de rapport construite pour l'impression. Aucune bibliothèque PDF. |
| Mises à jour | Module officiel `tauri-plugin-updater`, appelé **uniquement depuis Rust**, comme `tauri-plugin-opener`. Fichiers publiés dans les « Releases » du nouveau dépôt public par une action GitHub, signés par une clé dont seul l'utilisateur a la partie privée. |
| Systèmes publiés | Windows seulement. Le code des mises à jour marche aussi sur Mac, mais aucune version Mac n'est publiée à cette étape. |
| Installation | Rien ne s'installe sans un clic de l'utilisateur. La vérification, elle, est automatique (désactivable). |
| Identifiant | `fr.perso.monsuivi` ne change pas, pour que la nouvelle version remplace l'actuelle sans perdre la base ni les codes. |
| Nouvelles dépendances | `tauri-plugin-updater` (Rust) et l'action GitHub `tauri-apps/tauri-action`. Aucune autre, ni Rust ni npm. |
| Version | `0.3.0` à la fin (lot 29). |

---

## 2. Ce qui est une donnée personnelle

Est personnel, et ne doit apparaître dans **aucun** fichier du nouveau dépôt :

- l'identité : nom, prénom, e-mail, téléphone, date et lieu de naissance, IBAN, BIC, numéros de compte, identifiants client Trade Republic ;
- l'adresse e-mail des commits de l'ancien dépôt, et le nom de l'employeur qu'elle contient ;
- le nom d'utilisateur Windows (dans les chemins `C:\Users\<nom>\…`) : l'écrire `%USERPROFILE%` ;
- le portefeuille réel : titres détenus ou suivis, quantités, prix d'achat, montants des opérations, virements, intérêts, dividendes, dépenses par carte (noms de commerçants), dates des opérations, identifiants d'opérations ;
- toute valeur réelle du compte : valeur totale, gains, impôts.

N'est **pas** personnel : les données de marché publiques d'un titre (fiche, cours, chiffres de l'entreprise), les noms des types d'opérations Trade Republic, la forme des réponses, les valeurs fictives des tests (`+33600000000`, l'IBAN d'exemple `FR76 3000 6000 0112 3456 7890 189`, `a@b.example`, les clés commençant par `sk-ant-oat01-ab`).

---

## 3. Fichiers ajoutés ou modifiés

```
(nouveau dépôt)
├─ README.md                                (nouveau, lot 23)
├─ .gitignore                               (modifié, lot 23 : app/docs/tr-releves/)
├─ PLAN-3.md                                (copié, lot 23)
├─ .github\workflows\publier.yml            (nouveau, lot 28)
└─ app\
   ├─ NOUVEAUTES.md                         (nouveau, lot 28 : notes de chaque version)
   ├─ docs\
   │  ├─ tr-samples\…                       (relevés personnels remplacés, lot 23)
   │  ├─ *.md                               (nettoyés, lot 23)
   │  └─ publier.md                         (nouveau, lot 28 : publier une version)
   ├─ src\
   │  ├─ format.ts                          (modifié, lot 24 : montant, montantSigne, qte)
   │  ├─ main.ts                            (modifié, lots 24 à 27)
   │  ├─ api.ts                             (modifié, lots 25 à 27)
   │  ├─ styles\etape3.css                  (nouveau, lots 24 à 27)
   │  └─ ui\
   │     ├─ topbar.ts                       (modifié, lots 24 et 27)
   │     ├─ discret.ts                      (nouveau, lot 24)
   │     ├─ rapport.ts                      (nouveau, lots 25 et 26)
   │     ├─ miseAJour.ts                    (nouveau, lot 27)
   │     ├─ statusPanel.ts                  (modifié, lot 27)
   │     └─ bilanView.ts, fiscaliteView.ts, focusPanel.ts, gainsPanel.ts,
   │        chartView.ts, ficheView.ts      (modifiés, lot 24 ; bilan et fiscalité aussi aux lots 25 et 26)
   └─ src-tauri\
      ├─ Cargo.toml                         (modifié, lot 27)
      ├─ tauri.conf.json                    (modifié, lots 27, 28 et 29)
      ├─ tauri.publication.conf.json        (nouveau, lot 28)
      ├─ examples\tr_discovery.rs           (modifié, lot 23 : dossier de sortie)
      └─ src\
         ├─ lib.rs                          (modifié, lots 25 et 27)
         ├─ state.rs                        (modifié, lot 27)
         ├─ print.rs                        (nouveau, lot 25)
         └─ update.rs                       (nouveau, lot 27)
```

---

## 4. Contrats avec les services extérieurs

### 4.1 GitHub Releases (lots 27 à 29)

- Adresse lue par Vigie, en HTTPS uniquement :
  `https://github.com/{COMPTE}/{DEPOT}/releases/latest/download/latest.json`
- `latest.json` est écrit par `tauri-action`. Forme attendue :
  ```json
  {
    "version": "0.3.1",
    "notes": "…",
    "pub_date": "2026-12-15T10:00:00Z",
    "platforms": {
      "windows-x86_64": { "signature": "…", "url": "https://github.com/…/Vigie_0.3.1_x64-setup.exe" }
    }
  }
  ```
- Aucune autre adresse GitHub n'est appelée par l'application. Aucun jeton n'est livré dans l'application.

### 4.2 Module de mise à jour (`update.rs`)

Ajouter dans `app/src-tauri/Cargo.toml`, section `[dependencies]`, et **rien d'autre** :
```toml
tauri-plugin-updater = "2"
```
Enregistrement dans `lib.rs` : `.plugin(tauri_plugin_updater::Builder::new().build())`.
Fonctions utilisées (trait `tauri_plugin_updater::UpdaterExt`) :
- `app.updater()?.check().await?` → `Option<Update>` ;
- `update.version`, `update.body`, `update.date` ;
- `update.download_and_install(|reçu, total| …, || …).await?` ;
- puis `app.restart()`.

Il n'est appelé **que** depuis Rust : `capabilities/default.json` ne change pas.

**Si ça échoue** (nom de fonction absent) : lire la documentation du paquet installé (`cargo doc -p tauri-plugin-updater`), prendre la fonction équivalente, noter la correspondance dans `blocages.md`.

---

## 5. Écran et comportement

### 5.1 Mode discret (lot 24)

**Formats** (`format.ts`). Ajouter un état et trois fonctions ; ne pas modifier `eur`, `eurSigne`, `nombre`, `quantite`.
```ts
let discret = false;
const abonnes: (() => void)[] = [];
export const estDiscret = () => discret;
export function setDiscret(on: boolean): void { discret = on; abonnes.forEach((f) => f()); }
export function onDiscret(f: () => void): void { abonnes.push(f); }
const MASQUE = "••••";                       // 4 × U+2022
export const montant = (v: number, d: 0 | 2 = 2) => (discret ? `${MASQUE} €` : eur(v, d));
export const montantSigne = (v: number, d: 0 | 2 = 2) => (discret ? `${MASQUE} €` : eurSigne(v, d));
export const qte = (v: number) => (discret ? MASQUE : quantite(v));
```
Un montant masqué ne montre ni son signe ni sa taille. La couleur de hausse ou de baisse reste : le pourcentage à côté la montre déjà.

**Remplacements**. Seuls ces appels changent ; tous les autres (cours, prix de revient unitaire, indicateurs, pourcentages, coûts de Claude en dollars, jetons) restent tels quels.

| Fichier | Lignes actuelles (repères) | Remplacer |
|---|---|---|
| `topbar.ts` | total, gain du jour (10, 13) | `eur` → `montant`, `eurSigne` → `montantSigne` |
| `gainsPanel.ts` | 82, 83, 115, 130 | idem |
| `focusPanel.ts` | 73, 80 à 83, 98, 104 | idem, `quantite` → `qte`. **Exceptions** : 80 (« Prix de revient ») et 115 (prix d'une alerte) restent en `eur` |
| `bilanView.ts` | 198 à 206, 232, 241, 285 à 291, 303, 367, 399, 446, 506, 514, 517, 520, 521 | idem. 515, 516, 518 et 447 restent |
| `ficheView.ts` | 485, 488, 491, 498, 929, 931, 932 | idem. 489, 490, 930, 933 et les autres restent |
| `chartView.ts` | 464 (quantité d'une opération dans l'infobulle) | `quantite` → `qte` |
| `fiscaliteView.ts` | **tous** les `eur`, `eurSigne` et `quantite` | → `montant`, `montantSigne`, `qte`. Les `nombre(...pmp)` restent |

Les numéros de ligne sont ceux du commit de départ du lot 23 ; ils servent de repère. En cas de doute sur un appel non listé, la règle est celle du § 1 : un montant ou une quantité **de l'utilisateur** est masqué, un prix de marché ne l'est pas. Noter chaque cas douteux dans `a-valider.md`.

**Axes des graphiques en euros** : le `priceFormatter` de la courbe du Bilan (`bilanView.ts`, 164) et celui du graphique de `gainsPanel.ts` (49) renvoient `"••••"` quand `estDiscret()`. Chacun s'abonne avec `onDiscret` et appelle `chart.applyOptions({ localization: { … } })` pour se redessiner. Les axes des graphiques de cours ne changent pas.

**Textes de Claude** : le brief du jour et les réponses de l'assistant peuvent citer des montants. Dans `etape3.css` :
```css
body.discret .md { filter: blur(6px); user-select: none; }
```
(La classe `.md` est celle des textes en Markdown de `claudeCard.ts` et `assistantPanel.ts`.)

**Bouton** : dans la barre du haut, juste à gauche de `<div class="total">`, ajouter dans `index.html` :
```html
<button class="discret" type="button" id="discret" aria-pressed="false" title="Masquer les montants (D)"></button>
```
Son contenu est une icône d'œil en SVG de 16 px (`stroke="currentColor"`, sans remplissage), barrée quand le mode est actif. Mêmes dimensions, mêmes couleurs et même survol que le bouton `#theme`. `title` : « Masquer les montants (D) » ou « Afficher les montants (D) ».

**`ui/discret.ts`** (nouveau) exporte `createDiscret(refreshAll: () => void)` qui :
1. lit `ui.discret` (`"1"` ou `"0"`, `"0"` par défaut) au démarrage **avant le premier affichage**, appelle `setDiscret` et pose la classe `discret` sur `<body>` ;
2. à chaque bascule : `setDiscret(!estDiscret())`, classe de `<body>`, `aria-pressed`, `title`, `settingsSet("ui.discret", …)`, puis `refreshAll()`.

**`main.ts`** :
- `refreshAll` appelle `showGains()`, `showList()`, `chart.refresh()`, `focus.refresh()`, puis `bilan.refresh(false)` si la vue est le Bilan, `fiscalite.refresh()` si c'est la Fiscalité, et `fiche.updated(state.ficheIsin)` si c'est la Fiche ;
- raccourci : `d`, touche seule (`plain`), **dans toutes les vues**, ni pendant une saisie ni avec la recherche ouverte ;
- clic sur `#discret` : même bascule.

### 5.2 Rapport imprimable (lots 25 et 26)

**Principe** : un conteneur `<section id="rapport">` ajouté en fin de `<body>` est rempli juste avant l'impression, puis vidé. À l'écran, il est toujours caché ; à l'impression, il est seul visible.

`etape3.css` :
```css
#rapport { display: none; }
@media print {
  @page { size: A4; margin: 14mm; }
  body > :not(#rapport) { display: none !important; }
  #rapport { display: block; color: #111; background: #fff; font: 10pt/1.4 "Barlow", sans-serif; }
  #rapport h1 { font-size: 18pt; margin: 0 0 2mm; }
  #rapport h2 { font-size: 12pt; margin: 6mm 0 2mm; border-bottom: 0.3mm solid #999; break-after: avoid; }
  #rapport table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  #rapport th, #rapport td { padding: 1mm 1.5mm; border-bottom: 0.2mm solid #ddd; text-align: right; }
  #rapport th:first-child, #rapport td:first-child { text-align: left; }
  #rapport tr { break-inside: avoid; }
  #rapport .hausse { color: #1a7f37; } #rapport .baisse { color: #c62828; }
  #rapport .chiffres { display: grid; grid-template-columns: repeat(4, 1fr); gap: 3mm; }
  #rapport .chiffres div { border: 0.2mm solid #ccc; padding: 2mm; }
  #rapport .chiffres b { display: block; font-size: 13pt; }
  #rapport .pied { margin-top: 8mm; font-size: 8pt; color: #555; }
}
```
Les couleurs sont fixes (noir sur blanc) quel que soit le thème.

**`ui/rapport.ts`** (nouveau) exporte `imprimerBilan(scope, year)` et `imprimerFiscalite(year)`. Chacune :
1. lit les données avec la commande existante (`bilanGet(scope, year)` ou `taxYear(year)`) ;
2. construit le rapport dans `#rapport` avec `document.createElement` et `textContent` ;
3. remplace `document.title` par le nom de fichier proposé (`Vigie - Bilan 2026 - Tous les comptes`, `Vigie - Fiscalité 2026`), puis le remet à la fin ;
4. lance l'impression : `window.print()` sous Windows ; sur Mac, la commande `print_page` (ci-dessous) ;
5. à l'événement `afterprint`, vide `#rapport` et remet le titre.

Les montants du rapport utilisent `eur` et `eurSigne` (jamais masqués). En mode discret, les deux boutons « Exporter en PDF » sont **désactivés**, avec le `title` « Affiche les montants pour exporter (D) ».

**En-tête commun** : `h1` (« Bilan 2026 » ou « Fiscalité 2026 »), une ligne « Vigie · <périmètre> · édité le <date du jour en clair> ».

**Contenu du Bilan** (`imprimerBilan`), dans cet ordre :
1. `h2` « Chiffres clés » : grille `.chiffres` avec « Valeur actuelle », « Gain du jour », chaque entrée de `periods` (libellé, gain en euros, pourcentage), et « Rendement annuel moyen » si `irr` existe (avec `irrNote` en petit) ;
2. `h2` « Valeur et argent investi » : un SVG de 180 mm × 60 mm tracé à la main depuis `curve` (polyligne de la valeur en `#1f4e79`, escalier de l'argent investi en `#888` pointillé ; 4 graduations d'euros à gauche, mois en bas). Aucune bibliothèque ;
3. `h2` « Gains par mois en <année> » : tableau Mois | Gain | % (12 lignes, « — » si absent), plus une ligne « Total » ;
4. `h2` « Répartition » : deux tableaux côte à côte, « Par compte » et « Par type » (libellé, valeur, %) ;
5. `h2` « Positions » : tableau Titre | Compte | Quantité | Prix de revient | Valeur | Poids | Gain latent | Dividendes | Gain <année>. Les positions vendues (`soldOn`) sont à la fin, en gris, avec « vendue le <date> ».

Pied : « Chiffres calculés par Vigie à partir des opérations Trade Republic synchronisées. Ils peuvent différer des relevés officiels. »

**Contenu de la Fiscalité** (`imprimerFiscalite`), dans cet ordre :
1. `h2` « Résumé » : les mêmes lignes que le haut de la vue Fiscalité (`fiscaliteView.ts`, 127 à 135), avec les taux utilisés (`rates.ir`, `rates.ps`) ;
2. `h2` « Ventes du CTO », `h2` « Cessions de crypto-monnaies », `h2` « Dividendes et intérêts », `h2` « Moins-values reportées » : les mêmes colonnes et totaux que les tableaux de la vue. Une section vide affiche « Aucune ligne cette année. » ;
3. `h2` « PEA » : date d'ouverture, cinq ans, versements, plafond restant, valeur, gain, impôt en cas de retrait.

Pied : « Estimation indicative pour un résident fiscal français, calculée à partir des seules opérations Trade Republic. Elle ne remplace ni l'IFU ni la déclaration de revenus. »

Le tableau « Et si je vendais tout » n'est **pas** dans le rapport.

**Boutons** :
- Bilan : un bouton `<button type="button" class="bouton" id="bilanPdf">Exporter en PDF</button>` à droite de la ligne de titre « Gain de chaque jour » (avant `#bilanAnnee`). Il imprime le périmètre et l'année affichés ;
- Fiscalité : `<button type="button" class="bouton" id="fiscPdf">Exporter en PDF</button>` juste avant `#fiscExporter`. Il imprime l'année affichée.

**Commande Rust `print_page`** (`print.rs`, enregistrée dans `lib.rs`) : récupère la fenêtre `main` et appelle `window.print()`. Sous Windows elle n'est pas utilisée par l'écran.
**Si ça échoue** (pas de fonction `print`) : sur Mac, appeler `window.print()` comme sous Windows et le noter dans `a-valider.md`.

### 5.3 Mises à jour (lot 27)

**Configuration** (`tauri.conf.json`), section ajoutée au premier niveau :
```json
"plugins": {
  "updater": {
    "pubkey": "{CLE_PUBLIQUE}",
    "endpoints": ["https://github.com/{COMPTE}/{DEPOT}/releases/latest/download/latest.json"],
    "windows": { "installMode": "passive" }
  }
}
```
Au lot 27, la clé publique n'est pas encore connue : écrire `"pubkey": "A_REMPLACER_AU_LOT_28"`. La vérification échouera alors proprement (« Mise à jour impossible à vérifier »), ce qui est attendu jusqu'au lot 28.

**`update.rs`** (nouveau) : trois commandes, enregistrées dans `lib.rs`.

| Commande | Rôle |
|---|---|
| `update_check() -> Option<UpdateInfo>` | demande `latest.json` ; garde l'`Update` trouvé dans `AppState` (`Mutex<Option<Update>>`) ; renvoie `{ version, notes, date }` ou `null` |
| `update_install()` | prend l'`Update` gardé (erreur « Aucune mise à jour à installer » s'il n'y en a pas), le télécharge et l'installe en émettant `update-progress` `{ received, total }` au plus 4 fois par seconde, puis appelle `app.restart()` |
| `app_version() -> String` | renvoie `app.package_info().version` |

Règles :
- `update_install` n'installe **que** ce que `update_check` a trouvé. La signature est vérifiée par le module ; un fichier mal signé est refusé avec l'erreur « La mise à jour n'est pas signée correctement : rien n'a été installé. » ;
- une erreur de réseau pendant une vérification **automatique** n'est écrite que dans le journal (`tracing::warn!`), jamais dans `app_errors` ni à l'écran ;
- un système sans version publiée (Mac) est traité comme « aucune mise à jour ».

**`ui/miseAJour.ts`** (nouveau) :
- **Vérification automatique** : 15 secondes après le démarrage, puis toutes les 6 heures, si le réglage `update.auto` ne vaut pas `"0"` (activé par défaut).
- **Bandeau** : dans `index.html`, dans la barre du haut, juste avant `#discret` : `<button class="maj" type="button" id="maj" hidden></button>`. Quand une version est trouvée : texte « Version <x.y.z> disponible », couleur `--laiton`, visible. Il ne s'ouvre jamais tout seul.
- **Fenêtre « Mise à jour de Vigie »** (clic sur le bandeau), même construction et mêmes classes que la fenêtre « Réglages de Claude » de `claudeDialogs.ts`, fermée par `Échap` sauf pendant l'installation :
  - « Version installée : <a.b.c> · Nouvelle version : <x.y.z> du <date> » ;
  - « Nouveautés » puis les notes, en texte brut (`textContent`, `white-space: pre-wrap`, au plus 300 px de haut avec défilement) ;
  - « Tes données (base, réglages, codes) sont conservées. Vigie va se fermer puis redémarrer. » ;
  - boutons « Installer et redémarrer » et « Plus tard ».
- **Pendant l'installation** : boutons désactivés, barre de progression, texte « Téléchargement… <n> % » puis « Installation… ». En cas d'erreur : « La mise à jour a échoué : <message> », bouton « Fermer », le bandeau reste.
- **Panneau d'état** (`statusPanel.ts`) : en bas, une section « Version » avec :
  - « Vigie <a.b.c> » ;
  - une case « Rechercher les mises à jour automatiquement » (réglage `update.auto`) ;
  - un bouton « Rechercher maintenant ». Il affiche « Recherche… », puis « Vigie est à jour. », ou ouvre la fenêtre de mise à jour, ou affiche l'erreur en clair.

### 5.4 Publication (lot 28)

**`tauri.publication.conf.json`** (nouveau, à côté de `tauri.conf.json`) :
```json
{ "bundle": { "createUpdaterArtifacts": true } }
```
Il n'est utilisé que par l'action GitHub. Le `npm run tauri build` local reste inchangé et ne demande aucune clé.

**`app/NOUVEAUTES.md`** (nouveau) : une section `## <version>` par version, la plus récente en haut, en phrases simples pour l'utilisateur.

**`.github/workflows/publier.yml`** (nouveau) :
```yaml
# Publie une version de Vigie pour Windows quand un tag « vX.Y.Z » est poussé.
name: Publier une version

on:
  push:
    tags: ["v*"]

permissions:
  contents: write

jobs:
  windows:
    runs-on: windows-latest
    defaults:
      run:
        working-directory: app
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: 22
          cache: npm
          cache-dependency-path: app/package-lock.json
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: app/src-tauri
      - name: Installer les dépendances
        run: npm ci
      - name: Vérifier le numéro de version
        shell: pwsh
        run: |
          $tag = "${{ github.ref_name }}".TrimStart("v")
          $conf = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
          $pkg = (Get-Content package.json -Raw | ConvertFrom-Json).version
          $cargo = (Select-String -Path src-tauri/Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
          if ($tag -ne $conf -or $tag -ne $pkg -or $tag -ne $cargo) { throw "Tag $tag, tauri.conf.json $conf, package.json $pkg, Cargo.toml $cargo" }
      - name: Contrôles du code
        run: |
          cd src-tauri
          cargo test
          cd ..
          npx tsc --noEmit
      - name: Notes de version
        id: notes
        shell: pwsh
        run: |
          $tag = "${{ github.ref_name }}".TrimStart("v")
          $text = Get-Content NOUVEAUTES.md -Raw
          $m = [regex]::Match($text, "(?ms)^## $([regex]::Escape($tag))\s*\r?\n(.*?)(?=^## |\z)")
          if (-not $m.Success) { throw "Pas de section ## $tag dans NOUVEAUTES.md" }
          "body<<FIN_DES_NOTES`n$($m.Groups[1].Value.Trim())`nFIN_DES_NOTES" | Out-File -Append -Encoding utf8 $env:GITHUB_OUTPUT
      - uses: tauri-apps/tauri-action@v0
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}
        with:
          projectPath: app
          tagName: ${{ github.ref_name }}
          releaseName: Vigie ${{ github.ref_name }}
          releaseBody: ${{ steps.notes.outputs.body }}
          releaseDraft: false
          prerelease: false
          includeUpdaterJson: true
          args: --config src-tauri/tauri.publication.conf.json
```
**Si ça échoue** au premier essai (nom d'entrée de `tauri-action` refusé, chemin de `--config`) : corriger selon le message de l'action, noter la correction dans `blocages.md`, et laisser l'utilisateur relancer.

**`app/docs/publier.md`** (nouveau) : le mode d'emploi pour l'utilisateur, en français simple :
1. **Une seule fois, la clé de signature** :
   - générer la clé : `npx tauri signer generate -w "$env:USERPROFILE\.tauri\vigie.key"` (lancé dans `app`), avec un mot de passe ;
   - garder `vigie.key` et le mot de passe dans un gestionnaire de mots de passe. **Sans cette clé, plus aucune mise à jour ne pourra être publiée** : il faudrait réinstaller Vigie à la main avec une nouvelle clé ;
   - sur GitHub, « Settings → Secrets and variables → Actions », créer `TAURI_SIGNING_PRIVATE_KEY` (le contenu de `vigie.key`) et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` ;
   - donner le contenu de `vigie.key.pub` (la clé publique, qui n'est pas secrète) pour `tauri.conf.json`.
2. **À chaque version** :
   - changer le numéro dans `tauri.conf.json`, `package.json` et `Cargo.toml` (et `Cargo.lock` par `cargo check`) ;
   - écrire la section `## x.y.z` de `NOUVEAUTES.md` ;
   - commiter sur `main`, puis `git tag vx.y.z` et `git push origin main vx.y.z` ;
   - suivre l'action « Publier une version » dans l'onglet « Actions ». Les Vigie installées la proposeront dans les 6 heures, ou tout de suite par « Rechercher maintenant ».
3. **Avant chaque publication** : vérifier que `git status` ne montre aucun fichier de `app/docs/tr-releves/`.

---

## 6. Vérifications (dans `app\` du nouveau dépôt)

```
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
npx tsc --noEmit
npm run build
```
Toutes doivent passer à la fin de chaque lot à partir du lot 23.

---

## 7. Lots

### Lot 23 : Migration vers le dépôt public

Pré-requis : l'ancien dépôt est sur `main`, sans modification en cours (`git status` vide, en dehors de `PLAN-3.md`). `{NOM_PUBLIC}` et `{EMAIL_NOREPLY}` sont connus. Le dossier `C:\Users\<utilisateur>\Documents\GitHub\Vigie` n'existe pas ; s'il existe : ⛔ s'arrêter.

1. **Copie sans historique** : depuis l'ancien dépôt,
   ```
   mkdir ..\Vigie
   git archive HEAD | tar -x -C ..\Vigie
   copy PLAN-3.md ..\Vigie\
   ```
   Seuls les fichiers suivis sont copiés. `ref/`, `node_modules`, `target` et `.git` ne le sont pas.

2. **Relevés Trade Republic** (`app/docs/tr-samples/`) :
   - **gardés tels quels** (données de marché publiques) : `instrument-*.json`, `instrumentSuitability-*.json`, `stockDetails-*.json`, `ticker-*.json`, `neonSearch-*.json`, `neonSearchTags.json`, `neonNews-*.json`, `aggregateHistoryLight.json` (cours d'un titre), `accountPairs.json` (déjà anonymisé : `ACC1` à `ACC4`), `export-request.json` ;
   - **`account.json` et `relationships.json`** : déjà anonymisés (`XXX`). Vérifier qu'aucune valeur autre que `XXX`, `null`, un booléen ou un niveau d'expérience n'identifie la personne ; sinon la remplacer par `XXX` ;
   - **`export.csv`** : garder **à l'identique** l'en-tête et les 5 lignes dont l'identifiant commence par `b6b430d6`, `cec3ee4d`, `5904c131`, `01a08578`, `01a0620e` : les tests les lisent. Remplacer les **24 autres lignes** par des lignes fictives :
     - même nombre de lignes de chaque combinaison (`account_type`, `category`, `type`, `asset_class`) qu'avant ;
     - titres pris uniquement dans cette liste : Apple `US0378331005`, Air Liquide `FR0000120073`, LVMH `FR0000121014`, iShares Core MSCI World `IE00B4L5Y983`, Bitcoin `XF000BTC0017`, Ethereum `XF000ETH0019` ;
     - montants ronds inventés, entre 20 et 1 000 € ; dates entre le 2026-09-01 et le 2026-11-30 ; identifiants d'opération : nouveaux UUID aléatoires ;
     - colonnes de contrepartie et de description d'un virement ou d'une carte : `XXX` ;
   - **`timelineTransactions.json`** : garder exactement la structure des clés, mais **5 éléments seulement**, tous fictifs (2 achats de titres de la liste, 1 dividende, 1 virement entrant de 500 €, 1 paiement par carte de 12,50 € au commerçant « Boulangerie Exemple »). Identifiants : nouveaux UUID ; `avatar` d'un commerçant : `logos/merchant-exemple/v2` ;
   - **`timelineDetailV2.json`** : même structure, devenu l'achat fictif de 100,00 € d'Apple (`US0378331005`), frais de 1,00 €, le 2026-11-30 ;
   - **`compactPortfolioByType-ACC1.json`** (CTO) : mêmes catégories ; positions fictives Apple 4, LVMH 2, iShares Core MSCI World 15, avec des `averageBuyIn` inventés ;
   - **`compactPortfolioByType-ACC2.json`** (PEA) : mêmes catégories ; positions fictives Air Liquide 6, iShares Core MSCI World 10 ;
   - **`watchlist.json`** : les 6 ISIN de la liste ci-dessus, `createdDateTime` 1787529600000, `priceAdded` `"0.0"`.

   Les tests `reads_every_line_of_the_sample` (29 opérations), `amounts_follow_the_validated_rules`, `puts_crypto_and_pea_lines_in_their_accounts` et `reads_every_sample_file` (29 fichiers) doivent passer **sans changer le test**. Si l'un d'eux échoue, c'est le relevé fictif qu'il faut corriger.

3. **Documents** : dans `app/docs/*.md`, `PLAN.md`, `PLAN-2.md` et `README` (s'il y en a un), relire chaque fichier et remplacer chaque donnée personnelle (§ 2) par une formulation générale ou une valeur fictive cohérente avec les nouveaux relevés. À traiter au moins :
   - `tr-correspondances.md`, exemple de détail d'achat → l'achat fictif d'Apple de 100,00 € ;
   - `blocages.md`, lot 5 (`FREE_RECEIPT`) → « 2 réceptions de titres dans le PEA, en août et septembre 2026 », sans quantité ;
   - `a-valider.md`, liste des titres échantillonnés et tout montant réel ;
   - tout chemin `C:\Users\<nom>\` → `%USERPROFILE%\`.

   Ne rien changer d'autre dans ces fichiers.

4. **Relevés futurs** : dans `app/src-tauri/examples/tr_discovery.rs`, le dossier de sortie (`../docs/tr-samples`, aux 2 endroits) devient `../docs/tr-releves`. Ajouter `app/docs/tr-releves/` dans `.gitignore`. Le commentaire de tête du fichier dit : « Les relevés contiennent des données personnelles : ils restent dans `docs/tr-releves`, jamais commités. Seule une copie rendue fictive peut aller dans `docs/tr-samples`. »

5. **`README.md`** (racine, nouveau), en français, court :
   - ce qu'est Vigie (suivi et analyse d'un compte Trade Republic, pour Windows) ;
   - « Vigie ne passe aucun ordre de bourse » ;
   - « Projet personnel, sans lien avec Trade Republic. Il utilise un accès non officiel qui peut cesser de fonctionner à tout moment. » ;
   - « Toutes les données restent sur l'ordinateur ; les codes sont dans le coffre de Windows. » ;
   - installer : l'installeur de la dernière « Release » ; construire : les commandes de `PLAN.md` § 3.1 et `npm run tauri build` ;
   - aucune licence : « Tous droits réservés ».

6. **Vérification de publication**. Écrire un script Node `verifier-publication.cjs` dans un dossier **hors des deux dépôts** : `%USERPROFILE%\Documents\GitHub\verif-publication\`. Le lancer : `node verifier-publication.cjs <ancien dépôt> <nouveau dépôt>`. Il :
   - parcourt tous les fichiers texte du nouveau dossier, sauf `node_modules`, `target`, `dist` et `.git` ;
   - construit **à l'exécution**, sans rien écrire en dur dans le script, la liste des chaînes interdites :
     - les e-mails de `git -C <ancien> log --format=%ae` ;
     - `Users\<nom>` et `Users/<nom>`, où `<nom>` est la variable d'environnement `USERNAME` ;
     - les ISIN de l'**ancien** `export.csv`, de l'ancien `compactPortfolioByType-*.json` et de l'ancien `watchlist.json`, **moins** ceux qui figurent dans les fichiers gardés tels quels (étape 2) ;
     - les `title` de l'ancien `timelineTransactions.json` d'au moins 4 caractères ;
   - cherche aussi : IBAN (`\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){3,7}`), e-mails, numéros de téléphone français (`\+33 ?[1-9](?:[ .]?\d{2}){4}`), `sk-ant-` suivi d'au moins 20 caractères, `-----BEGIN`, en ignorant les valeurs fictives du § 2 et les e-mails en `example.com`, `example` ou `users.noreply.github.com` ;
   - écrit `rapport.txt` dans son dossier, avec une ligne par trouvaille (fichier, ligne, motif, extrait de 40 caractères) et le total.

   Corriger le nouveau dépôt jusqu'à **0 trouvaille**, ou ne laisser que des trouvailles qui sont des données de marché publiques, chacune expliquée dans `a-valider.md` **sans recopier la valeur**.

7. **Contrôles** : dans `..\Vigie\app`, `npm ci`, puis les vérifications du § 6.

8. **Premier commit** :
   ```
   cd ..\Vigie
   git init -b main
   git config user.name "{NOM_PUBLIC}"
   git config user.email "{EMAIL_NOREPLY}"
   git add -A
   git commit -m "Vigie 0.2.1, point de départ public"
   ```
   Vérifier `git log --format="%an <%ae>"` : une seule ligne, avec `{NOM_PUBLIC}` et `{EMAIL_NOREPLY}`.

⛔ **ARRÊT** : montrer à l'utilisateur :
- le `rapport.txt` ;
- la liste des fichiers modifiés par rapport à la copie brute (étapes 2 à 5) ;
- les commandes qu'**il** lance :
  1. sur GitHub, avec son compte personnel : créer le dépôt `{DEPOT}`, **public**, **vide** (sans README, sans licence, sans .gitignore) ;
  2. dans « Settings → Emails » de son compte : cocher « Keep my email addresses private » et « Block command line pushes that expose my email » ;
  3. puis :
     ```
     cd %USERPROFILE%\Documents\GitHub\Vigie
     git remote add origin https://github.com/{COMPTE}/{DEPOT}.git
     git push -u origin main
     ```
  4. enfin, ouvrir les maquettes `maquettes/etape2/*.html` du dépôt publié et confirmer que leurs montants et leurs titres sont **inventés** ; sinon le dire avant de continuer.

Attendre « continue ». Puis `git switch -c etape-3` dans le nouveau dépôt.

**Terminé quand** : le dépôt public existe avec un seul commit, le rapport ne contient aucune donnée personnelle, et toutes les vérifications passent.

### Lot 24 : Mode discret

Faire le § 5.1. Créer `styles/etape3.css` et l'importer dans `main.ts` après `etape2.css`.

**Vérifier** dans un navigateur avec de fausses données, comme aux lots 14 et 21 de l'étape 2 :
- avec `D`, puis en cliquant sur l'œil, **dans chaque vue** (Marchés en poste de travail et en plein écran, Bilan, Fiche d'un titre détenu, Fiscalité), aucun montant ni quantité de l'utilisateur ne reste visible, y compris dans les infobulles des graphiques et les axes en euros ;
- les cours, les prix de revient unitaires et les pourcentages restent visibles ;
- le texte du brief et les réponses de l'assistant sont flous ;
- `D` pendant une saisie (recherche, question à Claude, taux de la fiscalité) écrit la lettre et ne bascule pas ;
- après un redémarrage, le mode est retrouvé, **sans que les montants apparaissent un instant** au lancement.

**Terminé quand** : tout ce qui précède est vrai, et `a-valider.md` liste ce qui reste à voir dans la vraie fenêtre.

### Lot 25 : Rapport imprimable du Bilan

Faire le § 5.2 pour le Bilan : `#rapport`, les styles d'impression, `ui/rapport.ts` (`imprimerBilan`), le bouton `#bilanPdf`, la commande `print_page` (`print.rs`, `lib.rs`, `api.ts`).

**Vérifier** :
- dans la vraie application si possible, sinon avec l'aperçu d'impression du navigateur (fausses données) : le rapport tient sur des pages A4 lisibles, sans tableau coupé au milieu d'une ligne, et rien de l'écran normal n'apparaît ;
- avec l'imprimante « Microsoft Print to PDF » ou « Enregistrer au format PDF », le nom proposé est `Vigie - Bilan <année> - <périmètre>` ;
- après l'impression ou l'annulation, le titre de la fenêtre est revenu à « Vigie » et `#rapport` est vide ;
- en mode discret, le bouton est désactivé.

**Terminé quand** : tout ce qui précède est vrai, ou noté « à voir dans la vraie fenêtre » dans `a-valider.md`.

### Lot 26 : Rapport imprimable de la Fiscalité

Faire le § 5.2 pour la Fiscalité : `imprimerFiscalite` et le bouton `#fiscPdf`.

**Vérifier** : comme au lot 25. En plus, les totaux du rapport sont **identiques** à ceux de la vue pour la même année, et une année sans opération donne un rapport avec « Aucune ligne cette année. » dans chaque section.

**Terminé quand** : idem lot 25.

### Lot 27 : Mises à jour dans l'application

Faire le § 4.2 et le § 5.3 : dépendance, configuration (avec la clé « A_REMPLACER_AU_LOT_28 »), `update.rs`, `state.rs`, `lib.rs`, `api.ts`, `ui/miseAJour.ts`, le bandeau `#maj`, la section « Version » du panneau d'état.

**Tests Rust obligatoires** (sans réseau) :
- `update_install` sans vérification préalable renvoie l'erreur « Aucune mise à jour à installer » ;
- `app_version` renvoie la version de `tauri.conf.json`.

**Vérifier** à la main :
- au lancement, aucune fenêtre ni aucun message n'apparaît quand la vérification échoue (clé pas encore posée, ou pas de réseau) ;
- « Rechercher maintenant » affiche alors une erreur en clair, sans détail technique illisible ;
- la case « Rechercher les mises à jour automatiquement » est retrouvée au redémarrage ;
- pour l'aspect du bandeau et de la fenêtre : dans le navigateur avec de fausses données, simuler une réponse de `update_check` (version `9.9.9`, notes sur trois lignes).

**Terminé quand** : tout ce qui précède est vrai, et `a-valider.md` dit que l'essai réel se fera au lot 29.

### Lot 28 : Publication signée

⛔ **ARRÊT au début** : demander à l'utilisateur de suivre la partie 1 de `app/docs/publier.md` (§ 5.4). Comme ce fichier n'existe pas encore, lui montrer d'abord ce texte à l'écran. Il doit :
- générer la clé ;
- créer les deux secrets GitHub ;
- donner **seulement** `{CLE_PUBLIQUE}`, le contenu de `vigie.key.pub`.

Attendre la clé publique. Ne jamais demander la clé privée ni le mot de passe ; si l'utilisateur les colle quand même, ne pas les réutiliser, et lui conseiller de générer une nouvelle clé.

Puis :
1. remplacer `A_REMPLACER_AU_LOT_28` par `{CLE_PUBLIQUE}` dans `tauri.conf.json` ;
2. créer `tauri.publication.conf.json`, `.github/workflows/publier.yml`, `app/NOUVEAUTES.md` (vide, avec seulement un titre) et `app/docs/publier.md` (§ 5.4) ;
3. vérifier que `npm run tauri build` en local passe toujours **sans** clé de signature.

**Terminé quand** : les fichiers existent, la clé publique est posée, le build local passe.

### Lot 29 : Version 0.3.0 et première publication

1. Version `0.3.0` dans `tauri.conf.json`, `package.json`, `Cargo.toml` (et `Cargo.lock`).
2. `NOUVEAUTES.md`, section `## 0.3.0` :
   ```
   - Mode discret : la touche D masque tes montants, pour partager ton écran sans rien dévoiler.
   - Export PDF du Bilan et de la Fiscalité d'une année.
   - Vigie se met à jour toute seule : elle te prévient quand une nouvelle version est prête.
   ```
3. Vérifications du § 6, `npm run tauri build`, puis compléter `a-valider.md` (« Résumé pour le retour », comme à l'étape 2) et `mesures.md` (taille de l'installeur).
4. Commit `Lot 29 : Version 0.3.0`.

⛔ **ARRÊT** : donner à l'utilisateur ces étapes, qu'**il** fait :
1. fusionner `etape-3` dans `main`, puis `git tag v0.3.0` et `git push origin main v0.3.0` ;
2. suivre l'action « Publier une version » jusqu'au bout ; la « Release » `v0.3.0` doit contenir l'installeur, sa signature (`.sig`) et `latest.json` ;
3. installer cette 0.3.0 **à la main**, une seule fois : c'est la première version qui sait se mettre à jour ;
4. pour l'essai réel des mises à jour, publier une `0.3.1` qui ne change que `NOUVEAUTES.md` (« Essai de la mise à jour automatique »), puis, dans la 0.3.0 installée, « Rechercher maintenant » → « Installer et redémarrer ». Vérifier qu'après le redémarrage, la version affichée est 0.3.1 et que le portefeuille, les réglages et la connexion Trade Republic sont intacts.

**Terminé quand** : l'utilisateur confirme que la 0.3.1 s'est installée par la mise à jour automatique.
