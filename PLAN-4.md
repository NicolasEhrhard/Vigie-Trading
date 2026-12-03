# Plan de construction, étape 4 : Vigie 0.4.0

Cinq chantiers :

1. **Vitesse et présence** : rétablir le canal rapide entre l'écran et le cœur, faire enfin les mesures de l'étape 2, et ajouter une icône dans la zone de notification qui donne le gain du jour au survol.
2. **Veille plus intelligente** : les résultats trimestriels sur le graphique central, comme sur TradingView ; des alertes relatives, techniques et sur le portefeuille, qui se réarment ; « Pourquoi ça bouge ? » ; un agenda et les dividendes à venir.
3. **Comprendre le portefeuille** : l'intérieur des ETF, le risque, et ce que le portefeuille coûte vraiment.
4. **Fiscalité complète** : un simulateur de vente, la comparaison entre le PFU et le barème, les moins-values qui expirent, le compte à rebours du PEA et une aide à la déclaration.
5. **Le miroir des comportements** : ce que tes opérations disent de ta façon d'investir, calculé sur l'ordinateur.

L'application ne passe **toujours aucun** ordre de bourse et ne donne **aucun** conseil d'investissement : elle mesure, décrit et explique.

Plan rédigé le 2026-12-03. Il prolonge `PLAN.md`, `PLAN-2.md` et `PLAN-3.md` : tout ce qui n'est pas modifié ici reste vrai. Les lots continuent la numérotation : de 30 à 46.
Il n'y a pas de maquette : les textes, les places et les styles sont décrits ici. Pour le style, s'aligner sur les vues existantes (`styles/theme.css`, `etape2.css`, `etape3.css`).

---

## 0. Règles pour l'exécutant : à lire avant tout

Les règles de `PLAN.md` § 0, `PLAN-2.md` § 0 et `PLAN-3.md` § 0 s'appliquent, avec ces précisions :

1. **Dépôt** : `%USERPROFILE%\Documents\GitHub\Vigie-Trading`. Créer la branche `etape-4` depuis `main` au début du lot 30 ; tous les lots s'y font.
2. **Suivre les lots dans l'ordre**, un par un. Ne pas commencer un lot avant que le précédent soit terminé et commité.
3. **Ne rien ajouter** qui n'est pas écrit ici, ne rien renommer, ne rien « améliorer » en passant. Une amélioration qui semble utile se note dans `a-valider.md`, sous « Idées », sans la faire.
4. **Ne jamais modifier** `PLAN.md`, `PLAN-2.md`, `PLAN-3.md`, `PLAN-4.md`.
5. **Fin de chaque lot** : vérifier un par un les critères « Terminé quand », lancer les vérifications (§ 7), puis `git add -A` et `git commit -m "Lot N : <titre du lot>"`.
6. **Jamais de `git push`**, de tag poussé ni de publication. Seul l'utilisateur pousse.
7. **Données personnelles** (`PLAN-3.md` § 2) : aucune dans le dépôt, les messages de commit, `a-valider.md`, `blocages.md` ou `mesures.md`. Les mesures donnent des durées et des tailles, jamais un montant, un titre détenu ou un nombre d'opérations réel au-delà de l'ordre de grandeur (« environ 200 opérations »).
8. **Textes à l'écran** : toujours avec `textContent` ou `document.createElement`, jamais `innerHTML`.
9. **Mode discret** (lot 24) : tout nouveau montant ou nouvelle quantité de l'utilisateur passe par `montant`, `montantSigne`, `qte`, `sensPerso` ou `pctPerso` de `format.ts`. Les cours, les pourcentages de marché et les chiffres des sociétés (BPA, chiffre d'affaires) restent visibles. Les nouveaux graphiques en euros de l'utilisateur masquent leur axe et leurs infobulles comme ceux du lot 24.
10. **Pas de conseil** : aucun texte ne dit « achète », « vends », « garde », « tu devrais ». Les formulations sont descriptives : « Si tu vendais… », « Tes ventes ont… ». C'est valable aussi pour les instructions données à Claude.
11. **Fichier de retour** : `app/docs/a-valider.md`, une section `## Lot N` par lot. **Blocages** : `app/docs/blocages.md`, comme aux étapes précédentes.
12. **Données de test** : pour vérifier un écran, utiliser de fausses données dans un navigateur, comme aux lots 14, 21 et 24. Les relevés réels de Yahoo ou de Trade Republic restent dans `app/docs/tr-releves/` (ignoré par git). Seules les réponses de **données de marché publiques** (fiches, résultats, compositions d'ETF) peuvent être commitées, dans `app/docs/yahoo-samples/`.

### 0 bis. Présence de l'utilisateur

| Lot | L'utilisateur doit être là |
|---|---|
| 30 | **au début** : il confirme que la Vigie 0.3.9 installée est connectée, puis la ferme (⛔ ARRÊT) |
| 31 et 32 | non |
| 33 | **à la fin** seulement si une source de données manque (⛔ ARRÊT conditionnel, voir le lot) |
| 34 à 37 | non |
| 38 | conseillé : vérification dans la vraie fenêtre, avec le compte réel |
| 39 à 43 | non |
| 44 | **à la fin** : il valide les cases de la déclaration (⛔ ARRÊT) |
| 45 | non |
| 46 | **à la fin** : il pousse le tag (⛔ ARRÊT) |

---

## 1. Décisions déjà prises (ne pas les rediscuter)

| Sujet | Décision |
|---|---|
| Canal rapide | La règle de sécurité (CSP) autorise `ipc:` et `http://ipc.localhost` dans `connect-src`. Rien d'autre n'est ouvert. |
| Mesures | Les mesures de l'étape 2 sont faites **avant** (0.3.9) et **après** le canal rapide, sur la même machine, avec la même méthode que `mesures.md`. |
| Zone de notification | Fonction `tray-icon` de Tauri, **sans nouvelle dépendance**. Infobulle : gain du jour. Menu : Ouvrir, Mode discret, Quitter. Garder Vigie dans la zone de notification à la fermeture est un réglage, **désactivé par défaut**. |
| Dates des résultats | `stockDetails` de Trade Republic (`pastEvents[]` et `events[]`, type `EARNINGS_RELEASE`), déjà en cache dans `tr_documents`. |
| Chiffres des résultats | Yahoo Finance (BPA et chiffre d'affaires, publiés et attendus). Source exacte fixée par le relevé du lot 33. |
| Composition des ETF | Yahoo Finance, module `topHoldings` (10 premières lignes et répartition par secteur). Les frais courants (TER) viennent de Trade Republic (`instrument.fundInfo.ter`). |
| Pays des ETF | Aucune source gratuite fiable n'est connue. Les pays d'un ETF restent « ETF (plusieurs pays) », sauf si le relevé du lot 33 en trouve une. |
| Alertes | Une seule table remplace `alerts` ; les anciennes alertes sont reprises telles quelles. |
| Base | Une seule migration pour toute l'étape : `migrate_v4.sql` (§ 3), créée au lot 34. |
| Miroir | Un nouvel onglet « Miroir » (Ctrl 5). Tous les calculs sont locaux. Claude n'est appelé que sur demande, avec des chiffres agrégés **sans aucun montant**. |
| Fiscalité | Toujours une **estimation** pour un résident fiscal français. Les numéros de cases sont validés par l'utilisateur (lot 44) avant d'être affichés. |
| Nouvelles dépendances | **Aucune**, ni Rust ni npm. Seule la fonction `tray-icon` de la dépendance `tauri` est ajoutée. |
| Version | `0.4.0` à la fin (lot 46). |

---

## 2. Fichiers ajoutés ou modifiés

```
├─ PLAN-4.md                                (ce fichier)
└─ app\
   ├─ NOUVEAUTES.md                         (modifié, lot 46)
   ├─ docs\
   │  ├─ mesures.md                         (modifié, lots 30 et 31)
   │  ├─ yahoo-correspondances.md           (nouveau, lot 33)
   │  └─ yahoo-samples\*.json               (nouveau, lot 33 : données de marché publiques)
   ├─ src\
   │  ├─ main.ts, api.ts, state.ts          (modifiés)
   │  ├─ indicatorCatalog.ts                (modifié, lot 35 : indicateur « Résultats »)
   │  ├─ styles\etape4.css                  (nouveau)
   │  └─ ui\
   │     ├─ chartView.ts                    (modifié, lot 35)
   │     ├─ evenements.ts                   (nouveau, lot 35 : bulles « E » et « D » du graphique)
   │     ├─ focusPanel.ts                   (modifié, lot 36 : alertes)
   │     ├─ alertesPanel.ts                 (nouveau, lot 36)
   │     ├─ dayPanel.ts                     (modifié, lot 37 : « Pourquoi ça bouge ? »)
   │     ├─ bilanView.ts                    (modifié, lots 37 à 41)
   │     ├─ fiscaliteView.ts                (modifié, lots 42 à 44)
   │     ├─ miroirView.ts                   (nouveau, lot 45)
   │     ├─ discret.ts                      (modifié, lot 32)
   │     └─ statusPanel.ts                  (modifié, lot 32 : réglage de la zone de notification)
   └─ src-tauri\
      ├─ Cargo.toml                         (modifié, lot 32 : fonction tray-icon)
      ├─ tauri.conf.json                    (modifié, lots 31 et 46)
      └─ src\
         ├─ lib.rs                          (modifié)
         ├─ tray.rs                         (nouveau, lot 32)
         ├─ alerts.rs                       (réécrit, lot 36)
         ├─ db\migrate_v4.sql               (nouveau, lot 34)
         ├─ db\mod.rs, db\repo.rs           (modifiés, lot 34)
         ├─ market\yahoo.rs                 (modifié, lot 34 : jeton et quoteSummary)
         ├─ market\fundamentals.rs          (nouveau, lot 34)
         ├─ domain\earnings.rs              (nouveau, lot 34)
         ├─ domain\lookthrough.rs           (nouveau, lot 39)
         ├─ domain\risk.rs                  (nouveau, lot 40)
         ├─ domain\costs.rs                 (nouveau, lot 41)
         ├─ domain\tax.rs                   (modifié, lots 42 et 43)
         ├─ domain\declaration.rs           (nouveau, lot 44)
         ├─ domain\mirror.rs                (nouveau, lot 45)
         ├─ views\bilan.rs                  (modifié, lots 37 à 41)
         ├─ views\fiscalite.rs              (modifié, lots 42 à 44)
         ├─ views\evenements.rs             (nouveau, lots 35 et 37)
         └─ views\miroir.rs                 (nouveau, lot 45)
```

---

## 3. Base de données : `migrate_v4.sql` (lot 34)

Dans `db/mod.rs`, `SCHEMA_VERSION` passe à 4. La ligne `tx.execute_batch(MIGRATION_V3)?;` devient conditionnelle (`if version < 3`), et on ajoute `if version < 4 { tx.execute_batch(MIGRATION_V4)?; }`. Ajouter un test : une base en version 3 contenant deux alertes (une déclenchée, une non) passe en version 4 sans perte.

```sql
-- Réponses brutes des services de marché autres que Trade Republic (Yahoo).
CREATE TABLE market_documents(
  source     TEXT NOT NULL,            -- 'YAHOO'
  symbol     TEXT NOT NULL,            -- symbole Yahoo
  topic      TEXT NOT NULL,            -- 'earnings', 'fund'
  json       TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,         -- secondes Unix UTC
  PRIMARY KEY (source, symbol, topic)
) WITHOUT ROWID;

-- Alertes, toutes sortes confondues ; remplace `alerts`.
CREATE TABLE alerts_v4(
  id                INTEGER PRIMARY KEY,
  isin              TEXT,              -- NULL : alerte sur tout le portefeuille
  kind              TEXT NOT NULL CHECK (kind IN (
                      'PRICE_ABOVE','PRICE_BELOW','DAY_MOVE','VS_PRU','DRAWDOWN',
                      'RSI','MA_CROSS','HIGH_52W','LOW_52W','VOLUME',
                      'PORTFOLIO_DAY','EARNINGS_SOON')),
  params            TEXT NOT NULL,     -- JSON, voir § 5.4
  rearm             INTEGER NOT NULL,  -- 1 : se réarme ; 0 : une seule fois
  armed             INTEGER NOT NULL,  -- 1 : peut se déclencher
  created_at        INTEGER NOT NULL,
  last_triggered_at INTEGER
);
INSERT INTO alerts_v4(id, isin, kind, params, rearm, armed, created_at, last_triggered_at)
  SELECT id, isin,
         CASE direction WHEN 'ABOVE' THEN 'PRICE_ABOVE' ELSE 'PRICE_BELOW' END,
         json_object('price', price), 0,
         CASE WHEN triggered_at IS NULL THEN 1 ELSE 0 END,
         created_at, triggered_at
  FROM alerts;
DROP TABLE alerts;
ALTER TABLE alerts_v4 RENAME TO alerts;

-- Journal des alertes déclenchées, pour l'écran.
CREATE TABLE alert_log(
  id       INTEGER PRIMARY KEY,
  alert_id INTEGER NOT NULL,           -- pas de clé étrangère : l'alerte peut être supprimée
  ts       INTEGER NOT NULL,
  isin     TEXT,
  message  TEXT NOT NULL
);
CREATE INDEX ix_alert_log ON alert_log(ts);
```

**Si ça échoue** (`json_object` absent de la version de SQLite fournie par `rusqlite` en mode `bundled`) : écrire les paramètres de chaque ligne depuis Rust dans la même transaction, et le noter dans `blocages.md`.

Réglages nouveaux (table `settings`) : `tray.keep` (`"1"`/`"0"`, défaut `"0"`), `ui.discret` (`"1"`/`"0"`, copie de l'état de l'écran), `tax.tmi` (taux marginal, défaut `"30"`), `alerts.portfolio_day` (aucun défaut).

---

## 4. Contrats avec les services extérieurs

### 4.1 Yahoo Finance (lots 33 et 34)

Aujourd'hui, Vigie n'appelle que `https://query1.finance.yahoo.com/v8/finance/chart/{symbole}`. L'étape 4 ajoute **au plus** :

1. **Jeton d'accès** (nécessaire pour `quoteSummary`) :
   - `GET https://fc.yahoo.com` : la réponse (souvent 404, c'est normal) dépose un cookie ; le client `reqwest` garde déjà les cookies ;
   - `GET https://query1.finance.yahoo.com/v1/test/getcrumb` : le corps de la réponse est le jeton (`crumb`), en texte brut ;
   - garder le jeton en mémoire seulement (jamais dans la base ni dans le journal) ; le redemander après une réponse 401 ou 403, une seule fois par appel.
2. **Résultats et fonds** :
   `GET https://query2.finance.yahoo.com/v10/finance/quoteSummary/{symbole}?modules=<liste>&crumb=<jeton>`
   - actions : `modules=earningsHistory,earnings,calendarEvents` ;
   - ETF : `modules=topHoldings,fundProfile`.
3. **Si `quoteSummary` est refusé** (page de consentement européenne, jeton impossible à obtenir) : séries de résultats sans jeton,
   `GET https://query2.finance.yahoo.com/ws/fundamentals-timeseries/v1/finance/timeseries/{symbole}?type=quarterlyDilutedEPS,quarterlyTotalRevenue&period1=<5 ans avant>&period2=<maintenant>`.
   Cette source n'a **pas** les valeurs attendues (consensus) : la bulle n'affiche alors que les chiffres publiés.

Règles communes :
- au plus **1 appel par titre et par sujet tous les 24 heures**, plus un appel le lendemain d'une date de résultats connue ; 300 ms de pause entre deux appels, comme pour les cours ;
- seuls les titres **détenus, suivis ou ouverts** sont demandés ; jamais de crypto ;
- symbole : le premier symbole Yahoo de `chart_sources` (par `rank`) qui renvoie des modules non vides ; pour une action étrangère, la cotation d'origine (`TSLA`, et non `TL0.DE`) répond en général mieux. La règle exacte est fixée au lot 33 ;
- toute erreur : une ligne dans `app_errors`, source `YAHOO`, sujet `earnings` ou `fund`. Jamais de message à l'écran pour une donnée qui manque : l'élément n'est simplement pas affiché.

### 4.2 Trade Republic

Aucun nouvel abonnement. On utilise :
- `stockDetails` (déjà en cache) : `events[]` et `pastEvents[]` (types `EARNINGS_RELEASE`, `EARNINGS_CALL`, `DIVIDEND`, `ANNUAL_GENERAL_MEETING`), `expectedDividend`, `aggregatedDividends`, `company.beta` ;
- `instrument` (déjà en cache) : `fundInfo.ter` (texte, en %, par exemple `"0.190000"`), `fundInfo.useOfProfits`, `fundInfo.currency`.

Aujourd'hui `pastEvents` n'est pas lu (`tr-correspondances-2.md`) : le lire avec la même structure `StockEvent` que `events`.

---

## 5. Écran et comportement

### 5.1 Canal rapide (lot 31)

Dans `app/src-tauri/tauri.conf.json`, la CSP devient :
```
default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:
```
Dans la version construite, la console ne doit plus afficher `IPC custom protocol failed`.

**Allègement conditionnel de la fiche** : seulement si, après le canal rapide, l'ouverture d'une fiche déjà consultée dépasse 300 ms (médiane) :
- `instrument_sheet` n'envoie plus que les bougies **par jour des 2 dernières années** et **par semaine** avant (`market::candles::weekly`) ;
- le graphique de la fiche garde ses durées ; « Max » montre la partie hebdomadaire.
Sinon, ne rien changer et l'écrire dans `mesures.md`.

### 5.2 Zone de notification (lot 32)

- `Cargo.toml` : `tauri = { version = "2.12", features = ["tray-icon"] }`. Vérifier avec `npx tauri info` que les versions restent alignées (`blocages.md`, lot 1).
- `tray.rs` crée l'icône au démarrage (`TrayIconBuilder::with_id("vigie")`, icône `app.default_window_icon()`).
- **Infobulle**, mise à jour au plus toutes les 5 secondes, seulement si le texte change :
  - normal : `Vigie · Aujourd'hui +123,45 € (+0,82 %)` (mêmes chiffres que le carré du gain du jour, périmètre « tous les comptes ») ;
  - avant les premiers cours : `Vigie · En attente des cours` ;
  - déconnecté : `Vigie · Hors ligne` ;
  - mode discret : `Vigie · Mode discret`.
  - Windows limite l'infobulle à 127 caractères : ne jamais dépasser.
- **Sur Mac** seulement : le même texte, sans « Vigie · », est aussi affiché à côté de l'icône dans la barre des menus (`set_title`), et rien en mode discret.
- **Clic gauche** : afficher la fenêtre, la sortir de la réduction et lui donner le focus.
- **Menu (clic droit)** : « Ouvrir Vigie », « Mode discret » (case à cocher), séparateur, « Quitter Vigie ».
- **Calcul** : réutiliser `summarise` de `commands.rs`. Garder les `Entry` en mémoire et les relire seulement après `Event::Done` de la synchronisation, et non à chaque cours.
- **Mode discret partagé** : `discret.ts` écrit aussi le réglage `ui.discret` (commande `settings_set`) à chaque bascule et au lancement. La case du menu bascule le réglage puis envoie l'évènement `discret-changed` (`{ on: bool }`) ; l'écran l'applique comme un appui sur `D`.
- **Réglage** dans le panneau d'état, section « Version » ou nouvelle section « Fenêtre » : case « Garder Vigie dans la zone de notification quand je ferme la fenêtre » (`tray.keep`). Cochée, la fermeture (`CloseRequested`) cache la fenêtre au lieu de quitter. La première fois, une notification Windows dit : « Vigie continue de veiller dans la zone de notification. » « Quitter Vigie » du menu quitte toujours.

### 5.3 Résultats sur le graphique central (lots 34 et 35)

**Données** (`domain/earnings.rs`) : pour un ISIN, une liste triée de
```rust
pub struct EarningsEvent {
    pub day: NaiveDate,                 // date de publication (calendrier de Paris)
    pub upcoming: bool,
    pub period: Option<String>,         // « T3 2026 », d'après la fin de trimestre de Yahoo
    pub eps: Option<f64>,               // BPA publié
    pub eps_estimate: Option<f64>,      // BPA attendu
    pub revenue: Option<f64>,
    pub revenue_estimate: Option<f64>,
    pub currency: Option<String>,       // devise des comptes de la société
    pub reaction_pct: Option<f64>,      // variation du cours, calculée (voir plus bas)
}
pub struct DividendEvent { pub day: NaiveDate, pub upcoming: bool, pub amount: Option<f64>, pub currency: Option<String> }
```
- **Dates** : `EARNINGS_RELEASE` de `pastEvents` et `events` (Trade Republic). Les dates de Yahoo ne servent que si Trade Republic n'en a pas.
- **Chiffres** : associer chaque résultat Yahoo à la date Trade Republic la plus proche, **à 7 jours au plus** ; sinon, le résultat Yahoo garde sa propre date.
- **Trimestre** : d'après la date de fin de trimestre de Yahoo (`quarter` ou `asOfDate`) : T1 se termine en mars, T2 en juin, etc. Un exercice décalé garde le trimestre civil ; c'est écrit dans l'infobulle : « trimestre clos fin septembre 2026 ».
- **Surprise** : `(publié − attendu) / |attendu| × 100`, absente si l'attendu manque ou vaut 0.
- **Réaction du cours** : variation entre la dernière clôture **avant** la publication et la première clôture **après**, avec les bougies par jour du graphique. Une publication avant l'ouverture compte pour son jour ; l'heure n'étant pas toujours connue, prendre la clôture de la veille de la publication et celle du lendemain. L'infobulle dit « Réaction du cours : +4,2 % (de la veille au lendemain) ».
- **Dividendes** : `DIVIDEND` de `pastEvents` et `events`, avec `dividend.amount`.
- Tests obligatoires : association à 7 jours, surprise, trimestre, réaction du cours sur des bougies inventées, absence de chiffres Yahoo.

**Commande** `chart_events(isin) -> { earnings: EarningsEvent[], dividends: DividendEvent[] }` (`views/evenements.rs`). Elle lit le cache seulement ; s'il a plus de 24 heures, elle lance une mise à jour en arrière-plan puis envoie `events-updated` (`{ isin }`).

**Écran** :
- `indicatorCatalog.ts` : nouvel élément non calculé `EVENTS`, libellé « Résultats et dividendes », présent par défaut sur les actions (pas sur les ETF ni les cryptos), avec une croix comme « Volume » et remis par le menu d'ajout s'il a été retiré (`blocages.md`, lot 8). Ses réglages : deux cases, « Résultats » et « Dividendes », cochées par défaut.
- `ui/evenements.ts` dessine, **dans une couche HTML au-dessus du graphique** (pas des marqueurs de la série), une rangée de bulles collée en bas du panneau des prix, juste au-dessus de l'échelle de temps :
  - bulle ronde de 18 px, lettre « E » (résultats) ou « D » (dividende), police de l'application, gras ;
  - **E** : fond vert (`--hausse`) si le BPA dépasse l'attendu, rouge (`--baisse`) s'il est en dessous, gris neutre s'il n'y a pas d'attendu ; bulle **à venir** : contour pointillé gris, fond transparent ;
  - **D** : fond bleu ou laiton (`--laiton`) ;
  - position horizontale : `chart.timeScale().timeToCoordinate(time)` ; pour une date à venir au-delà de la dernière bougie, `logicalToCoordinate(dernierIndex + n)`, où `n` est le nombre de jours ouvrés (unité Jour) ou de semaines (unité Semaine) ; aux unités de moins d'un jour, les bulles à venir ne sont pas dessinées ;
  - position verticale : bas du premier panneau (`chart.panes()[0].getHeight()`) moins 22 px ;
  - redessinées à chaque changement de plage visible (`subscribeVisibleLogicalRangeChange`), de taille et d'unité ; une bulle hors de la zone visible n'est pas dessinée ; deux bulles à moins de 20 px se décalent de 20 px vers le haut ;
  - si une publication est à venir dans les 60 jours, augmenter la marge droite (`rightOffset`) juste assez pour que sa bulle soit visible à la durée « 6M » ou moins.
- **Infobulle au survol d'une bulle E** (même style que l'infobulle du graphique) :
  ```
  Résultats T3 2026
  Publiés le 21 oct. 2026 · trimestre clos fin septembre 2026
  BPA                0,50 $   attendu 0,45 $   +11,1 %
  Chiffre d'affaires 25,18 Md$  attendu 24,80 Md$  +1,5 %
  Réaction du cours  +4,2 % (de la veille au lendemain)
  ```
  À venir : « Prochains résultats le 28 janv. 2027 », puis « BPA attendu 0,52 $ » si Yahoo le donne. Les montants de la société s'écrivent dans sa devise, avec « k », « M », « Md » ; ce ne sont pas des montants de l'utilisateur : ils restent visibles en mode discret.
- **Infobulle d'une bulle D** : « Dividende · détaché le 12 juin 2026 · 0,79 € par action ».
- **Clic sur une bulle** : l'infobulle reste ouverte jusqu'à un clic ailleurs ou Échap.
- La fiche du titre (`ficheView.ts`) n'est pas modifiée.

### 5.4 Alertes (lot 36)

**Sortes et paramètres** (`params`, JSON) :

| `kind` | Paramètres | Se déclenche quand | Évaluée |
|---|---|---|---|
| `PRICE_ABOVE` / `PRICE_BELOW` | `{ price }` | le cours Trade Republic franchit le prix | à chaque cours |
| `DAY_MOVE` | `{ pct }` (positif) | \|variation du jour\| ≥ `pct` | à chaque cours |
| `VS_PRU` | `{ pct }` (signé) | gain latent en % ≥ `pct` si positif, ≤ `pct` si négatif | à chaque cours |
| `DRAWDOWN` | `{ pct }` (positif) | cours ≤ plus haut des 52 dernières semaines × (1 − `pct`/100) | à chaque cours |
| `RSI` | `{ below?, above? }` | RSI 14 jours de la dernière clôture sous `below` ou au-dessus de `above` | à chaque clôture |
| `MA_CROSS` | `{ fast: 50, slow: 200 }` | la moyenne courte croise la longue (dans un sens ou l'autre) | à chaque clôture |
| `HIGH_52W` / `LOW_52W` | `{}` | nouveau plus haut (ou plus bas) sur 52 semaines | à chaque cours |
| `VOLUME` | `{ factor }` (défaut 2) | volume du jour ≥ `factor` × moyenne des 20 jours précédents | à chaque clôture |
| `PORTFOLIO_DAY` | `{ pct }` (positif) | \|gain du jour du portefeuille en %\| ≥ `pct` (`isin` NULL) | toutes les 5 s, avec la zone de notification |
| `EARNINGS_SOON` | `{ days }` (défaut 3) | une publication de résultats est dans `days` jours ou moins | une fois par jour, à 8 h (heure de Paris) |

- RSI, moyennes et volume : utiliser `domain/technique.rs` et `domain/indicators.rs` sur les bougies par jour en cache ; « à chaque clôture » veut dire après chaque mise à jour des bougies par jour, et une fois au lancement.
- **Réarmement** (`rearm = 1`) : une alerte déclenchée passe `armed = 0` ; elle redevient `armed = 1` quand sa condition est **franchement** fausse :
  - prix : le cours repasse de l'autre côté du seuil d'au moins 1 % ;
  - `DAY_MOVE`, `PORTFOLIO_DAY`, `HIGH_52W`, `LOW_52W`, `VOLUME` : le jour de bourse suivant ;
  - `VS_PRU`, `DRAWDOWN` : l'écart repasse sous le seuil d'au moins 2 points ;
  - `RSI` : retour entre 40 et 60 ; `MA_CROSS` : jamais besoin, chaque croisement est un nouvel évènement ;
  - `EARNINGS_SOON` : après la publication.
  Une alerte qui ne se réarme pas reste affichée, grisée, avec « Déclenchée le … », comme aujourd'hui.
- **Notification Windows** (via l'évènement existant `alert-triggered`), titre = nom du titre, texte selon la sorte, par exemple :
  « Hausse de 5,3 % aujourd'hui », « Plus de 20 % au-dessus de ton prix de revient », « 15 % sous son plus haut d'un an », « RSI à 27 », « La moyenne 50 jours passe au-dessus de la 200 jours », « Nouveau plus haut sur un an », « Volume 3,1 fois supérieur à la moyenne », « Résultats dans 3 jours (le 21 oct.) ». Portefeuille : titre « Vigie », texte « Ton portefeuille fait −2,4 % aujourd'hui ».
  **En mode discret**, aucun montant ni pourcentage de gain personnel dans la notification (`VS_PRU`, `PORTFOLIO_DAY`) : « Une alerte de ton portefeuille s'est déclenchée. »
- Chaque déclenchement écrit une ligne dans `alert_log`.
- Alertes possibles sur **tout titre** : détenu, suivi ou simplement ouvert. `VS_PRU` seulement sur un titre détenu.

**Écran** :
- **Panneau de droite d'un titre** (`focusPanel.ts`, bloc `#alertes`) : la saisie actuelle (un prix) devient une liste déroulante « Me prévenir quand… » avec les sortes ci-dessus en phrases (« le cours dépasse », « le cours passe sous », « le cours bouge de plus de … % dans la journée », « mon gain dépasse … % / ma perte dépasse … % », « le cours recule de … % depuis son plus haut d'un an », « le RSI passe sous 30 ou au-dessus de 70 », « la moyenne 50 jours croise la 200 jours », « nouveau plus haut ou plus bas sur un an », « le volume dépasse … fois la moyenne », « des résultats approchent »), le champ utile, et une case « Me prévenir à chaque fois » (`rearm`), cochée par défaut sauf pour les prix.
- **Nouveau panneau « Alertes »** (`alertesPanel.ts`), ouvert par une cloche dans la barre du haut, à gauche de l'œil du mode discret, et par la palette (Ctrl K, « Alertes ») : deux parties,
  1. « Mes alertes » : toutes les alertes, par titre, avec la phrase, l'état (Active / Déclenchée le …) et une croix ; en tête, l'alerte du portefeuille : « Me prévenir quand mon portefeuille bouge de plus de … % dans la journée » ;
  2. « Dernières alertes » : les 50 dernières lignes de `alert_log`, avec l'heure ; un clic ouvre le titre.
  La cloche porte un point laiton quand une alerte s'est déclenchée depuis la dernière ouverture du panneau.

### 5.5 « Pourquoi ça bouge ? », agenda et dividendes à venir (lot 37)

- **« Pourquoi ça bouge ? »** : dans le panneau du gain du jour (`dayPanel.ts`), chaque ligne dont la variation du jour dépasse ±3 % porte un petit bouton « Pourquoi ? ». Il déplie, sous la ligne :
  - les 5 titres d'actualité les plus récents de ce titre (48 dernières heures), lus dans le cache des actualités, avec leur source et l'heure ; un clic ouvre l'article ;
  - si un évènement de l'agenda tombe la veille, le jour même ou le lendemain (résultats, dividende détaché, assemblée) : « Résultats publiés hier », etc. ;
  - un bouton « Demander à Claude » qui ouvre le panneau de l'assistant avec la question préremplie « Pourquoi <nom> bouge-t-il de <variation> aujourd'hui ? » (variation en %, jamais de montant), **sans l'envoyer** ;
  - si les actualités sont désactivées : « Active les actualités (onglet Actualités) pour voir les titres de presse. »
  La même notification `DAY_MOVE` ouvre, au clic, le panneau du gain du jour avec cette ligne dépliée.
- **Agenda** : nouvelle section « À venir » dans le Bilan, après les périodes : les 30 prochains jours, pour les titres détenus puis suivis, triés par date. Une ligne : date, nom, genre (« Résultats », « Dividende détaché », « Paiement du dividende », « Assemblée générale »), et pour un dividende le montant par action. Vide : « Rien d'annoncé dans les 30 prochains jours. »
- **Dividendes à venir sur 12 mois** : dans la même section, une ligne « Dividendes attendus sur 12 mois : 345 € (estimation) », avec une infobulle « D'après les dividendes reçus ces 12 derniers mois, rapportés à tes quantités actuelles. » Calcul, par ligne détenue : somme, sur les 12 derniers mois, des dividendes reçus **par action** (montant ÷ quantité détenue ce jour-là), multipliée par la quantité actuelle. En dessous, le détail par mois sur 12 mois (barres), en plaçant chaque dividende au même mois l'an prochain. Masqué en mode discret.

### 5.6 L'intérieur des ETF (lot 39)

**Données** (`domain/lookthrough.rs`), à partir de `topHoldings` (Yahoo) pour chaque ETF détenu :
- `holdings[]` : symbole, nom, poids (en %) des 10 premières lignes ;
- `sectorWeightings[]` : poids de 11 secteurs.

**Secteurs communs** : les 11 secteurs de Yahoo, en français :

| Clé Yahoo | Libellé |
|---|---|
| `technology` | Technologie |
| `financial_services` | Finance |
| `healthcare` | Santé |
| `consumer_cyclical` | Consommation cyclique |
| `consumer_defensive` | Consommation de base |
| `industrials` | Industrie |
| `communication_services` | Communication |
| `energy` | Énergie |
| `basic_materials` | Matériaux |
| `utilities` | Services aux collectivités |
| `realestate` | Immobilier |

Les secteurs Trade Republic des actions détenues (`instrument_tags`, type `sector`) sont ramenés à ces 11 :

| Identifiants Trade Republic | Secteur commun |
|---|---|
| `software`, `computers`, `electronics` | Technologie |
| `banking`, `insurance`, `holdings` | Finance |
| `pharma`, `health`, `biotech` | Santé |
| `consumer`, `trade`, `shopping`, `tourism`, `textiles`, `automobiles` | Consommation cyclique |
| `food`, `alcoholtobacco` | Consommation de base |
| `aviation`, `constructions`, `machinery`, `transportation`, `electrics`, `print`, `services`, `environment` | Industrie |
| `communication` | Communication |
| `oil` | Énergie |
| `chemicals`, `mining`, `materials`, `forestry` | Matériaux |
| `energy` | Services aux collectivités |
| `realestate` | Immobilier |
| tout autre identifiant | Non classé |

Si la base contient un secteur absent de ce tableau, le compter « Non classé » et le noter dans `a-valider.md`, sans le nom du titre.

**Calculs** :
- **Secteurs réels** : chaque action compte pour sa valeur dans son secteur ; chaque ETF répartit sa valeur selon `sectorWeightings` (normalisés à 100 % ; le reste, liquidités ou obligations, va dans « Autres actifs ») ; un ETF sans données reste « ETF (sans détail) » ; les cryptos restent « Crypto-monnaies ».
- **Exposition réelle par société** : pour chaque société, valeur détenue en direct + somme, sur les ETF, de (valeur de l'ETF × poids de la société). Associer une ligne d'ETF à une action détenue par le symbole Yahoo (présent dans `chart_sources`), sinon par le nom normalisé (minuscules, sans accents, sans « inc », « corp », « sa », « se », « plc », « ag », « nv », « class a/b/c »). Afficher les 15 premières.
- **Recouvrement** : une société présente dans au moins 2 sources (en direct ou dans plusieurs ETF) porte la mention « dans 3 de tes lignes ».
- Seules les 10 premières lignes de chaque ETF sont connues : la page le dit (« D'après les 10 premières lignes de chaque ETF ») et le total de l'exposition affichée ne prétend pas couvrir tout le portefeuille.

**Écran** (Bilan, section « Répartition ») : une bascule « Telle quelle / Vue de l'intérieur » au-dessus du graphique des secteurs ; « Vue de l'intérieur » utilise les secteurs réels. En dessous, un tableau « Exposition réelle par société » : nom, en direct, via les ETF, total, poids dans le portefeuille, mention de recouvrement. Les montants sont masqués en mode discret ; les poids en % restent visibles.

### 5.7 Risque (lot 40)

**Série de base** : la valeur du portefeuille chaque jour (`domain/bilan.rs`, `curve`), avec les flux (achats, ventes, dividendes). Rendement du jour, **sans l'effet des versements** :
`r_t = (V_t − F_t) / V_{t−1} − 1`, où `F_t` = achats − ventes − dividendes reçus le jour `t` (convention identique à celle des périodes du Bilan). Les jours avec `V_{t−1} ≤ 0` sont ignorés.

**Indicateurs** (`domain/risk.rs`), sur 1 an glissant et depuis l'origine, par périmètre (tous les comptes, PEA, CTO, Crypto) :

| Indicateur | Calcul | Texte d'aide |
|---|---|---|
| Volatilité annuelle | écart type de `r_t` × √252 (√365 pour le compte Crypto seul) | « De combien ton portefeuille varie, en moyenne, sur un an. » |
| Pire baisse | plus forte baisse d'un sommet à un creux de l'indice cumulé ∏(1 + r_t), avec les deux dates et la date de retour au sommet (ou « pas encore revenu ») | « La plus forte chute que tu as traversée. » |
| Bêta face au MSCI World | covariance(r, r_indice) / variance(r_indice), sur les jours communs, indice `EUNL.DE` (déjà utilisé par le Bilan) | « 1,2 : quand le marché mondial fait 1 %, ton portefeuille fait 1,2 % en moyenne. » |
| Corrélation au MSCI World | coefficient de Pearson sur les mêmes jours | — |
| Pire et meilleure journée | min et max de `r_t`, avec la date | — |
| Nombre effectif de lignes | 1 / Σ(poids²), sur les poids actuels (ETF comptés comme une ligne) | « Tes 12 lignes pèsent comme 4,3 lignes de même taille. » |
| Poids des 5 premières lignes | somme des 5 plus grands poids | — |
| Exposition par devise | valeur par devise de cotation principale (`chart_sources.currency` de rang 1 ; ETF : `fundInfo.currency`) | « Un ETF coté en euros peut contenir des actions en dollars. » |

**Par ligne** (tableau) : volatilité annuelle sur 1 an et bêta face au MSCI World, calculés sur les bougies par jour en cache (`candles`, source choisie), et **contribution au risque** = poids × bêta de la ligne ÷ bêta du portefeuille. Moins de 60 jours communs : « — ».

**Matrice de corrélation** des 10 plus grosses lignes, sur 1 an de rendements par jour : grille colorée (du bleu pour −1 au rouge pour +1, blanc à 0), valeur au survol.

Moins de 60 jours de rendement : la section affiche « Il faut au moins 60 jours d'historique. »

Tests obligatoires : volatilité, pire baisse et bêta sur des séries inventées dont le résultat se calcule à la main ; neutralité d'un versement (un achat le jour `t` ne crée pas de rendement).

**Écran** : nouvelle section « Risque » dans le Bilan, après « Répartition ». Les pourcentages restent visibles en mode discret ; aucun montant ici, sauf l'exposition par devise (masquée).

### 5.8 Ce que ça coûte vraiment (lot 41)

`domain/costs.rs`, par année et depuis l'origine, par périmètre :

| Poste | Calcul |
|---|---|
| Frais d'ordres | Σ `transactions.fee` |
| Frais courants des ETF | Σ sur chaque jour détenu de (valeur de l'ETF ce jour-là × TER / 365), avec `tr_daily_close` et la quantité détenue ce jour-là. TER absent : la ligne dit « frais courants inconnus pour 1 ETF ». |
| Impôts retenus | Σ `transactions.tax` (dividendes et intérêts) |
| Impôt estimé | « Impôt restant estimé » de la Fiscalité pour l'année (`tax.rs`, `summary.tax_left`) ; seulement pour les années complètes et l'année en cours, marqué « estimation » |
| Coût de sortie actuel | Σ sur les lignes détenues de (valeur au prix moyen − valeur au prix de vente), avec le cours vendeur de Trade Republic (`LivePrice`, s'il est connu) ; crypto : rien |

Puis :
- « Total des frais et impôts » de l'année et depuis l'origine ;
- « Part de tes gains » : total ÷ (gains + total), en % : « Les frais et impôts représentent 7,4 % de ce que ton portefeuille a produit depuis l'origine. » Gains ≤ 0 : « — » ;
- « Au rythme actuel » : frais courants des ETF projetés sur 12 mois avec les valeurs actuelles.

Tests obligatoires : frais courants d'un ETF détenu la moitié de l'année ; achat et vente dans l'année ; TER absent.

**Écran** : section « Ce que ça coûte » dans le Bilan, après « Risque » : un tableau (postes en lignes, colonnes « <année choisie> » et « Depuis l'origine »), puis les deux phrases. Montants masqués en mode discret ; les pourcentages restent visibles.

### 5.9 Fiscalité (lots 42 à 44)

Ce qui existe déjà et ne change pas : plus-values du CTO, cessions de crypto (article 150 VH bis), dividendes et intérêts, moins-values reportables avec leur dernière année d'usage, PEA (ouverture, cinq ans, versements, plafond, impôt en cas de retrait), « Tout vendre » sur le CTO, export CSV et PDF.

**a. Simulateur de vente** (lot 42), nouvelle section « Simuler une vente » :
- choix : « Une ligne du CTO », « Une crypto », « Un retrait du PEA » ;
- CTO : liste des lignes détenues, quantité (défaut : tout ; curseur et champ), cours (défaut : cours actuel, modifiable). Résultat : prix de vente, prix de revient (PMP), plus- ou moins-value, **imputation** sur les moins-values reportables encore utilisables et sur le résultat déjà réalisé dans l'année, impôt supplémentaire au PFU, et « Ce qu'il resterait de moins-values à reporter » ;
- crypto : quantité et cours ; formule 150 VH bis avec la valeur **actuelle** de tout le portefeuille crypto et le prix total d'acquisition actuel ; tient compte des cessions déjà faites dans l'année et du seuil de 305 € (« Avec cette vente, tes cessions de l'année dépasseraient 305 € : toutes deviendraient imposables ») ;
- PEA : montant du retrait ; part de gain = retrait × (gain ÷ valeur) ; avant cinq ans : PFU complet et « Ce retrait fermerait le plan » ; après : prélèvements sociaux seulement ;
- en tête : « Simulation indicative. Vigie ne passe aucun ordre. »
- `domain/tax.rs` : nouvelles fonctions `simulate_cto`, `simulate_crypto`, `simulate_pea`, testées (imputation partielle, seuil de 305 € franchi, retrait du PEA avant et après cinq ans). Commande `tax_simulate`.

**b. PFU ou barème** (lot 43), nouvelle section « PFU ou barème » :
- champ « Ton taux marginal d'imposition » : 0, 11, 30, 41 ou 45 % (`tax.tmi`) ;
- PFU = base × taux IR du PFU (12,8 %) + prélèvements sociaux (comme aujourd'hui) ;
- barème = (dividendes bruts × 60 % + intérêts + plus-values nettes après imputation + plus-values crypto imposables) × TMI + prélèvements sociaux sur la base sans abattement ;
- afficher les deux impôts et l'écart : « Avec un taux marginal de 30 %, le barème coûterait 120 € de plus que le PFU. » ;
- en dessous, en petit : « L'option pour le barème vaut pour tous tes revenus de capitaux de l'année, pas seulement ceux de Trade Republic. Ne sont pas comptés : la CSG déductible (6,8 %) l'année suivante, l'abattement pour durée de détention des titres achetés avant 2018, et le reste de ton foyer fiscal. »
- Test : un cas chiffré à la main.

**c. Échéances** (lot 43) :
- moins-values reportables : celles dont `usable_until` = année en cours sont marquées « Dernière année d'usage » en laiton ; en tête de la vue, si l'une d'elles a un reste > 0 : « 120 € de moins-values ne seront plus utilisables après le 31 décembre <année>. » ;
- PEA : sous « Cinq ans le », ajouter « dans 1 an, 4 mois et 12 jours » (ou « depuis le … ») ; le jour des cinq ans, une notification Windows, une seule fois (réglage `tax.pea_five_years_notified`) : « Ton PEA a cinq ans aujourd'hui. Ses gains ne supportent plus que les prélèvements sociaux. »

**d. Aide à la déclaration** (lot 44), nouvelle section « Pour ta déclaration <année> », seulement pour une année terminée :
- un tableau « Case — Ce qu'elle contient — Montant », calculé dans `domain/declaration.rs` à partir de `TaxYear`, pour au moins :
  - formulaire 2042 : dividendes bruts (2DC), intérêts (2TR), crédit d'impôt des retenues étrangères (2AB), plus-values nettes de valeurs mobilières (3VG) ou moins-value nette (3VH), plus-values de cessions de crypto (3AN) ou moins-value (3BN), prélèvements sociaux déjà payés ou acompte déjà versé s'il y en a (2CK, 2BH) ;
  - formulaire 2086 : une colonne par cession de crypto, avec les lignes de la notice (date, valeur globale du portefeuille, prix de cession, frais, prix total d'acquisition, fractions déjà imputées, plus-value) ;
  - formulaire 2074, si des moins-values antérieures sont imputées ;
  - rappel en clair : « Les comptes ouverts hors de France se déclarent sur le formulaire 3916 (et 3916-bis pour un compte d'actifs numériques). Vérifie si c'est ton cas. »
- tous les numéros de cases sont **des valeurs à valider** : l'exécutant les prend dans la notice officielle de l'année (impots.gouv.fr), cite la notice (nom et année) dans `a-valider.md`, et **s'arrête** (⛔ lot 44) avant de les afficher ;
- en tête : « Aide indicative. Compare avec l'IFU ou les documents fiscaux de Trade Republic, s'il y en a, avant de déclarer. » ;
- l'export CSV (`tax_export`) et le rapport PDF (`imprimerFiscalite`) reçoivent ce tableau, en dernière section.

### 5.10 Le miroir des comportements (lot 45)

Nouvel onglet **« Miroir »**, Ctrl 5 (Cmd 5 sur Mac), après « Actualités ». Périmètre : sélecteur « Tous les comptes / PEA / CTO / Crypto », comme le Bilan. Tout est calculé dans `domain/mirror.rs` à partir des opérations, de `tr_daily_close` et des bougies par jour en cache.

Chaque section a un titre, **un chiffre principal**, une phrase d'explication neutre, et un détail repliable. Moins de 5 évènements utiles : « Pas encore assez d'opérations pour le dire. »

1. **Vendre les gagnants, garder les perdants ?** (effet de disposition)
   - Chaque jour où une vente a lieu dans un compte, compter pour **chaque ligne détenue dans ce compte** ce jour-là : gain réalisé (ligne vendue en gain), perte réalisée (vendue en perte), gain latent (non vendue, au-dessus du PRU), perte latente (non vendue, en dessous du PRU), avec le cours de clôture Trade Republic du jour.
   - Part des gains réalisés = GR ÷ (GR + GL) ; part des pertes réalisées = PR ÷ (PR + PL).
   - Chiffre principal : les deux parts (« 42 % de tes lignes en gain ont été vendues, contre 11 % de celles en perte »).
   - Phrase : « Quand la première part est nettement plus haute, on parle d'effet de disposition : on encaisse vite les gains et on garde les pertes. »
2. **Après tes ventes**
   - Pour chaque vente : variation du cours Trade Republic 1 mois, 3 mois, 6 mois et 1 an après (si la date est passée).
   - Chiffre principal : médiane de la variation à 3 mois.
   - Détail : un tableau par vente : date, titre, prix de vente, variation à 1, 3, 6 et 12 mois, et « Si tu avais gardé : +120 € à 3 mois » (montant masqué en mode discret).
3. **Acheter après une hausse ?**
   - Pour chaque achat : variation du titre sur les 20 jours de bourse précédents.
   - Chiffre principal : la part des achats faits après une hausse de plus de 10 %.
   - Détail : un histogramme des variations (tranches de 5 %).
4. **Renforcer à la baisse ou à la hausse**
   - Pour chaque achat sur une ligne déjà détenue : prix d'achat sous ou au-dessus du PRU du moment.
   - Chiffre principal : « 7 renforcements sous ton prix de revient, 3 au-dessus. »
5. **Combien de temps tu gardes**
   - Pour chaque position entièrement vendue : durée entre le premier achat et la vente qui la solde ; durée médiane des positions soldées en gain et de celles soldées en perte.
   - Chiffre principal : les deux médianes (« 4 mois pour les gains, 11 mois pour les pertes »).
6. **Ton rythme**
   - Opérations d'achat et de vente par mois (barres sur 24 mois) ; rotation annuelle = ventes de l'année ÷ valeur moyenne du portefeuille ; frais d'ordres de l'année (lot 41).
   - Chiffre principal : le nombre moyen d'opérations par mois sur 12 mois.

**Commenter avec Claude** (en bas de la vue, désactivé sans accès à Claude) : bouton « Demander à Claude de commenter mon miroir ». Il envoie à l'assistant **seulement** les chiffres principaux des 6 sections (parts, médianes, nombres d'opérations), **sans aucun montant, nom de titre ni date précise**, avec l'instruction : « Commente ces mesures de comportement d'un investisseur particulier, en français, de façon neutre et pédagogique. N'indique aucun titre à acheter ou vendre et ne donne aucun conseil d'investissement personnalisé. » La réponse s'affiche dans le panneau de l'assistant.

Tests obligatoires (`mirror.rs`) : un jeu d'opérations inventées où chaque chiffre principal se calcule à la main ; une position soldée en plusieurs ventes ; un renforcement le jour même du premier achat (ne compte pas comme renforcement).

---

## 6. Ce qui ne change pas

- Aucune fonction d'achat, de vente, de plan d'épargne ou de virement.
- Les fiches, les actualités, Claude (sauf le préremplissage du lot 37 et le bouton du lot 45), les mises à jour automatiques et la publication.
- L'identifiant `fr.perso.monsuivi`, le dossier `%APPDATA%\mon-suivi`, le nom de l'exécutable.

---

## 7. Vérifications (dans `app\`)

```
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
npx tsc --noEmit
npm run build
```
Toutes doivent passer à la fin de chaque lot.

---

## 8. Lots

### Lot 30 : Mesures de référence (0.3.9)

⛔ **ARRÊT au début** : demander à l'utilisateur d'ouvrir la Vigie 0.3.9 installée, de vérifier qu'elle est connectée et à jour, puis de la fermer. Attendre « continue ».

1. `git switch -c etape-4`.
2. Écrire le programme de mesure **hors du dépôt**, dans `%USERPROFILE%\Documents\GitHub\mesures-vigie\` (Node 22, sans dépendance : `fetch` et `WebSocket` intégrés). Il lance la Vigie installée avec la variable d'environnement `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`, s'y attache par le protocole de débogage de Chrome, et mesure avec la méthode de `mesures.md` :
   - lancement → données en cache affichées (5 lancements) ;
   - changement de titre déjà en cache (2 passages sur 20 titres, unité Jour, période 6M) ;
   - ouverture du Bilan, données en cache (11 fois) ;
   - ouverture d'une fiche déjà consultée (21 titres ou moins, 5 fois chacun) ;
   - mémoire après 10 minutes, sans analyse Claude ;
   - pendant les mesures, noter si la console affiche `IPC custom protocol failed`.
   La mesure de mémoire **avec** une analyse Claude n'est faite que si l'accès à Claude est configuré ; sinon, l'écrire.
3. Écrire les résultats dans `mesures.md`, nouvelle section « Étape 4, référence (0.3.9) », au format des sections existantes (tableau, méthode, limites). Aucune donnée personnelle (§ 0, point 7).

**Terminé quand** : chaque mesure a un résultat ou une raison écrite, et rien n'a été modifié dans `app/` en dehors de `docs/mesures.md`.

### Lot 31 : Canal rapide

1. Faire le § 5.1 (CSP).
2. `npm run tauri build`, installer la version construite **par-dessus** la 0.3.9 (même identifiant), relancer les mesures du lot 30 avec le même programme.
3. Compléter `mesures.md` : section « Étape 4, canal rapide », avec les deux colonnes « 0.3.9 » et « canal rapide », et le verdict par rapport aux objectifs de l'étape 2.
4. Si l'ouverture d'une fiche dépasse encore 300 ms en médiane : faire l'allègement conditionnel du § 5.1, mesurer à nouveau, ajouter une troisième colonne.

**Terminé quand** : le message `IPC custom protocol failed` n'apparaît plus, les mesures sont écrites, et la fiche respecte 300 ms ou l'écart est expliqué.

### Lot 32 : Icône dans la zone de notification

Faire le § 5.2.

**Tests Rust obligatoires** : le texte de l'infobulle pour un gain positif, négatif, nul, sans cours, en mode discret ; il ne dépasse jamais 127 caractères.

**Vérifier** à la main, dans la vraie application :
- l'infobulle suit le carré du gain du jour (même montant, même %) ;
- `D` dans la fenêtre change l'infobulle en moins de 6 secondes ; la case du menu bascule le mode dans la fenêtre ;
- clic gauche : la fenêtre revient au premier plan, même réduite ;
- réglage décoché : fermer la fenêtre quitte Vigie et l'icône disparaît ; coché : la fenêtre se cache, l'icône reste, les alertes de prix arrivent toujours ;
- « Quitter Vigie » quitte dans tous les cas.

**Terminé quand** : tout ce qui précède est vrai, ou noté « à voir » dans `a-valider.md` (Mac en particulier).

### Lot 33 : Relevé Yahoo

But : connaître la forme exacte des réponses de Yahoo **avant** d'écrire le code.

1. Ajouter à `examples/tr_discovery.rs` une commande `yahoo` (`cargo run --example tr_discovery -- yahoo`), ou un exemple séparé `examples/yahoo_discovery.rs`, qui :
   - obtient le jeton (§ 4.1, point 1) et écrit si c'est possible ;
   - demande `quoteSummary` avec les modules d'action pour `TSLA`, `TTE.PA` et `AIR.PA`, puis avec la cotation européenne d'une action américaine (`TL0.DE`) ;
   - demande les modules de fonds pour `EUNL.DE`, `SXR8.DE` et `CW8.PA` (ETF publics) ;
   - demande les séries `fundamentals-timeseries` pour `TSLA` et `TTE.PA` ;
   - écrit chaque réponse dans `app/docs/yahoo-samples/` (ce sont des données de marché publiques, sans cookie ni jeton : **retirer le jeton de toute URL écrite**).
2. Écrire `app/docs/yahoo-correspondances.md`, au format de `tr-correspondances-2.md` : pour chaque donnée du § 5.3 et du § 5.6, le chemin exact dans la réponse, le type, l'unité et un exemple ; la règle de choix du symbole ; ce qui manque.
3. Chercher aussi, dans ces réponses, une répartition **par pays** d'un ETF. S'il n'y en a pas, l'écrire.

⛔ **ARRÊT conditionnel** : si **ni** `quoteSummary` **ni** `fundamentals-timeseries` ne donnent de BPA publié, ou si `topHoldings` est vide pour les trois ETF, s'arrêter et présenter la situation à l'utilisateur avec ce qui a été essayé. Sinon, continuer.

**Terminé quand** : les relevés et `yahoo-correspondances.md` existent, et chaque champ utilisé aux lots 34 et 39 y a son chemin.

### Lot 34 : Données des résultats et des fonds

1. Migration `migrate_v4.sql` (§ 3), avec son test.
2. `market/yahoo.rs` : jeton et `quoteSummary` (§ 4.1) ; `market/fundamentals.rs` : mise à jour du cache `market_documents` (sujets `earnings` et `fund`) selon les règles du § 4.1, lancée après chaque synchronisation du portefeuille pour les titres détenus et suivis, et à l'ouverture d'un titre.
3. `tr/models.rs` : lire `pastEvents` (§ 4.2).
4. `domain/earnings.rs` : § 5.3, partie « Données », avec ses tests sur les relevés du lot 33.
5. Commande `chart_events` et évènement `events-updated` (`views/evenements.rs`, `lib.rs`, `api.ts`).

**Terminé quand** : `chart_events` renvoie, sur les relevés du lot 33 chargés dans une base de test, des résultats datés avec BPA, attendus et surprises, et les tests passent.

### Lot 35 : Résultats sur le graphique central

Faire le § 5.3, partie « Écran ». Créer `styles/etape4.css` et l'importer dans `main.ts` après `etape3.css`.

**Vérifier** dans un navigateur avec de fausses données (8 trimestres passés, dont un sans attendu, et une publication à venir dans 20 jours ; 3 dividendes) :
- les bulles sont alignées sur la bonne bougie à chaque unité (Jour, Semaine) et suivent le défilement et le zoom ;
- la bulle à venir est visible en 6M ; aux unités de moins d'un jour, elle n'est pas dessinée ;
- couleurs : vert, rouge, gris, pointillé ;
- infobulles : textes du § 5.3 ; elles restent dans le graphique près des bords ;
- retirer « Résultats et dividendes » enlève les bulles ; le menu d'ajout le propose à nouveau ;
- ETF et crypto : aucune bulle ;
- mode discret : bulles et infobulles inchangées.

**Terminé quand** : tout ce qui précède est vrai, et `a-valider.md` liste ce qui reste à voir dans la vraie fenêtre.

### Lot 36 : Alertes

Faire le § 5.4 : `alerts.rs` réécrit (évaluation par sorte, réarmement, textes), appels depuis la boucle des cours (`sync.rs`, `check_alerts`), depuis la mise à jour des bougies par jour, depuis la boucle de la zone de notification (`PORTFOLIO_DAY`) et une fois par jour à 8 h (`EARNINGS_SOON`) ; commandes `alert_add` (avec `kind`, `params`, `rearm`), `alerts_list`, `alert_remove`, `alert_log` ; écran (`focusPanel.ts`, `alertesPanel.ts`, cloche).

**Tests Rust obligatoires** : chaque sorte se déclenche et ne se déclenche pas aux bonnes valeurs ; réarmement de chaque famille ; une alerte sans réarmement ne se déclenche qu'une fois ; reprise des anciennes alertes par la migration ; texte de notification en mode discret.

**Vérifier** à la main : créer une alerte de chaque sorte sur un titre avec de fausses données ; la cloche et « Dernières alertes » ; une alerte de prix créée en 0.3.9 est toujours là après la mise à niveau.

**Terminé quand** : tout ce qui précède est vrai.

### Lot 37 : « Pourquoi ça bouge ? », agenda et dividendes à venir

Faire le § 5.5. Commande `agenda(scope)` (`views/evenements.rs`) ; le calcul des dividendes à venir dans `views/bilan.rs`, testé (un titre à deux dividendes par an dont la quantité a doublé depuis).

**Vérifier** : avec de fausses données, une ligne à +6 % dans le panneau du gain du jour montre « Pourquoi ? », ses actualités et le bouton Claude (question préremplie, non envoyée, sans montant) ; l'agenda trie par date ; les dividendes attendus sont masqués en mode discret.

**Terminé quand** : tout ce qui précède est vrai.

### Lot 38 : Point d'étape

Pas de nouvelle fonction. Relire `a-valider.md` des lots 30 à 37, construire la version (`npm run tauri build`), l'installer et vérifier **dans la vraie fenêtre** ce qui avait été noté « à voir », avec le compte réel. Corriger les défauts trouvés (et seulement eux), un commit par correction. Mettre à jour `a-valider.md`.

**Terminé quand** : il ne reste dans `a-valider.md` que ce qui ne peut pas être vu sans l'utilisateur, chaque point expliqué.

### Lot 39 : L'intérieur des ETF

Faire le § 5.6 (`domain/lookthrough.rs`, `views/bilan.rs`, `bilanView.ts`).

**Tests Rust obligatoires** : normalisation des poids, « Autres actifs », ETF sans données, association par symbole puis par nom, recouvrement, table des secteurs Trade Republic.

**Vérifier** avec de fausses données (2 ETF Monde et une action présente dans les deux) : bascule, tableau d'exposition, mention de recouvrement, mode discret.

**Terminé quand** : tout ce qui précède est vrai.

### Lot 40 : Risque

Faire le § 5.7 (`domain/risk.rs`, `views/bilan.rs`, `bilanView.ts`). Le temps de `bilan_get` ne doit pas dépasser 50 ms sur une copie de la base réelle (comme à l'étape 2, copie supprimée ensuite) ; sinon, calculer le risque dans une commande séparée `risk_get`, appelée après l'affichage du reste du Bilan.

**Terminé quand** : les tests passent, la section s'affiche avec de fausses données, et le temps est noté dans `mesures.md`.

### Lot 41 : Ce que ça coûte vraiment

Faire le § 5.8 (`domain/costs.rs`, `views/bilan.rs`, `bilanView.ts`). Ajouter la section au rapport PDF du Bilan (`rapport.ts`), après les positions.

**Terminé quand** : les tests passent, la section s'affiche avec de fausses données, et le PDF la contient.

### Lot 42 : Simulateur de vente

Faire le § 5.9 a.

**Vérifier** avec de fausses données : chaque type de simulation ; le curseur et le champ de quantité restent synchronisés ; une simulation ne modifie rien d'autre dans la vue ; mode discret (montants masqués, simulateur utilisable).

**Terminé quand** : tout ce qui précède est vrai.

### Lot 43 : PFU ou barème, et échéances

Faire le § 5.9 b et c.

**Terminé quand** : les tests passent ; avec de fausses données, la comparaison, l'avertissement des moins-values et le compte à rebours du PEA s'affichent ; la notification des cinq ans ne part qu'une fois (essai en changeant la date d'ouverture du PEA dans les réglages de test).

### Lot 44 : Aide à la déclaration

1. Relever dans les notices officielles de l'année (formulaires 2042, 2042-C, 2074, 2086, 3916 et 3916-bis, sur impots.gouv.fr) les numéros de cases et de lignes du § 5.9 d. Les écrire dans `a-valider.md` sous forme de tableau « Case — Libellé officiel — Ce que Vigie y met — Source (notice, année, page) ». Faire de même pour la question des retenues étrangères (2AB) et de l'acompte (2CK) : d'après les types d'opérations Trade Republic de la base de test, qu'est-ce qui est retenu, et par qui ?
2. ⛔ **ARRÊT** : présenter ce tableau à l'utilisateur et attendre sa validation, ou ses corrections.
3. Après validation seulement : `domain/declaration.rs` (testé sur l'année fictive des tests de `tax.rs`), la section de la vue, l'export CSV et le rapport PDF.

**Terminé quand** : les cases affichées sont exactement celles validées, et l'export et le PDF les contiennent.

### Lot 45 : Le miroir des comportements

Faire le § 5.10 : `domain/mirror.rs`, `views/miroir.rs` (commande `mirror_get(scope)`), `ui/miroirView.ts`, l'onglet, Ctrl 5, l'entrée dans la palette, et le bouton Claude.

**Vérifier** avec de fausses données : chaque section ; « Pas encore assez d'opérations » ; mode discret ; le texte envoyé à Claude (l'écrire dans `a-valider.md`) ne contient aucun montant, aucun nom de titre et aucune date précise.

**Terminé quand** : tout ce qui précède est vrai.

### Lot 46 : Version 0.4.0

1. Version `0.4.0` dans `tauri.conf.json`, `package.json`, `Cargo.toml` (et `Cargo.lock`).
2. `NOUVEAUTES.md`, section `## 0.4.0`, en phrases simples, au tutoiement, comme les sections précédentes : une phrase par nouveauté visible (canal rapide : « Vigie est plus rapide pour changer de titre et ouvrir une fiche » seulement si les mesures le montrent ; icône de la zone de notification ; résultats sur le graphique ; nouvelles alertes et cloche ; « Pourquoi ? » ; agenda et dividendes attendus ; intérieur des ETF ; risque ; ce que ça coûte ; simulateur ; PFU ou barème ; échéances ; aide à la déclaration ; Miroir).
3. Vérifications du § 7, `npm run tauri build`, puis compléter `a-valider.md` (« Résumé pour le retour ») et `mesures.md` (taille de l'installeur).
4. Commit `Lot 46 : Version 0.4.0`.

⛔ **ARRÊT** : donner à l'utilisateur ces étapes, qu'**il** fait :
1. relire `a-valider.md` ;
2. fusionner `etape-4` dans `main`, puis `git tag v0.4.0` et `git push origin main v0.4.0` ;
3. suivre l'action « Publier une version » ; la Vigie installée proposera la 0.4.0.

**Terminé quand** : l'utilisateur confirme que la 0.4.0 s'est installée par la mise à jour automatique et que le portefeuille, les alertes existantes et les réglages sont intacts.
