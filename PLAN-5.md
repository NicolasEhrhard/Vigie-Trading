# Plan de construction, étape 5 : Vigie 0.8.0

Plan du 14 décembre 2026. Point de départ vérifié dans le dépôt : `main`, `aaaecfc`, Vigie 0.7.3, SQLite v4. Ce plan prolonge [PLAN.md](PLAN.md), [PLAN-2.md](PLAN-2.md), [PLAN-3.md](PLAN-3.md) et [PLAN-4.md](PLAN-4.md). Le dernier lot numéroté est le 46. La cible 0.8.0 est proposée pour les quatre premiers chantiers. La seconde livraison regroupe les autres améliorations, sous le numéro indicatif 0.9.0. Vérifier les versions au moment de construire.

Point de départ produit : [article de The Kobeissi Letter, 13 décembre 2026](https://x.com/KobeissiLetter/status/2132142721993204221) et [texte consulté](https://threadreaderapp.com/user/KobeissiLetter). Vigie doit aider à répondre à quatre questions. Qu’attendait-on avant les résultats ? Que valent mes scénarios au cours du jour ? Qu’est-ce qui a changé sur les marchés ? Qu’est-ce que cela représenterait pour mon portefeuille ?

**Ordre demandé** — Les numéros ci-dessous reprennent les sept améliorations de l’analyse. Les lots suivent leur propre numérotation.

| Ordre | Chantier | Première livraison utilisable | Limite principale | Lots |
|---|---|---|---|---|
| 1 | Attentes du marché | Attendus datés, publiés, écarts, réaction relative | Historique du CA attendu absent des relevés actuels | 47 à 50 |
| 3 | Valorisation probabiliste | Trois scénarios personnels, sensibilité au prix | Probabilités subjectives | 51 et 52 |
| 4 | Radar macroéconomique | Courbe US, EUR/USD, taux FR et DE, agenda | Fréquences, licences et accès au calendrier | 53 à 55 |
| 5 | Crises et expositions | Chocs directs, exposition documentée via ETF, relecture historique | Compositions incomplètes et cours anciens | 56 à 59 |
| — | Livraison des quatre priorités | 0.8.0 | Les extensions conditionnelles ne bloquent pas le socle | 60 |
| 2 | Ma conviction | Journal daté, arguments opposés, réexamens | Validation personnelle | 61 |
| 6 | Miroir | Opérations clôturées, biais, comparaison passive | Qualité des flux et des frais | 62 et 63 |
| 7 | Contre-analyse | Dossier de preuves, objections, inconnues | Données autorisées et traçables | 64 |
| — | Synthèse | Briefing local et seconde livraison | Dépend des modules présents | 65 et 66 |

La partie la plus urgente est la mémoire des attentes. Une observation manquée aujourd’hui peut être impossible à reconstituer demain. Le simulateur (§ 5.3) et les chocs directs (§ 5.5) sont entièrement réalisables hors ligne. Aucune clé payante n’est nécessaire pour ces deux fonctions.

---

## 0. Règles pour l’exécutant

1. Reprendre les § 0 des plans précédents et la confidentialité de PLAN-3 § 2. À l’implémentation, partir d’un état connu de `main`, branche proposée `codex/etape-5`. Préserver les travaux locaux. Ne sélectionner pour chaque commit que les fichiers du lot. Ne pas modifier les plans antérieurs.
2. Exécuter les lots dans l’ordre. À chaque fin de lot, vérifier « Terminé quand », exécuter le § 7, noter le résultat dans `app/docs/a-valider.md`, les obstacles dans `app/docs/blocages.md` et les mesures dans `app/docs/mesures.md`. Commit local « Lot N : titre ». Aucun envoi, tag, abonnement ou publication automatique.
3. Dépôt public. Utiliser uniquement des cas fictifs ou des échantillons publics dont la redistribution est permise. Ne jamais déposer une base, une clé, un cookie, une URL signée, une composition sous licence, une note personnelle ou une capture du compte. Les tests automatisés fonctionnent sans réseau ni compte.
4. Vigie reste en lecture seule vis-à-vis du courtier. Aucune recommandation, aucun ordre, aucun dimensionnement conseillé. Les calculs sont faits dans Rust. Claude explique ce qui peut être étayé. Sans Claude, toutes les mesures restent utilisables.
5. Textes par `textContent` ou création de nœuds, jamais de HTML issu d’une source. Réutiliser `format.ts`, `discret.ts`, `montant`, `montantSigne`, `qte`, `sensPerso`, `pctPerso`. En mode discret masquer aussi les hypothèses personnelles, les notes, les infobulles, les axes, les attributs accessibles et les résumés qui révèlent une position. Laisser visibles les données publiques.
6. Une source est **mesurée** si une réponse a été contrôlée pour ce plan, **relevée** si le dépôt en conserve un exemple, **documentée** si seule sa documentation a été étudiée. L’accès technique ne tranche pas les droits de stockage, d’affichage ou de redistribution. Pour chaque connecteur, noter séparément ces droits et la date de vérification. Si l’un manque pour l’usage envisagé, garder le mode manuel ou le lien officiel et poursuivre les autres lots.
7. Le compte réel n’est utile que pour une recette facultative de mise à jour. Pas de demande d’identifiants. Une dépense, une nouvelle transmission de données personnelles ou une publication nécessitent une décision distincte. Les sources sans clé et les données fictives suffisent pour la recette principale.

## 1. Décisions de conception

- **Une donnée, une origine, deux dates.** Conserver la période concernée et le moment où Vigie l’a observée. Ajouter l’heure de publication si le fournisseur la donne. Conserver les révisions. Une date sans heure reste une date. Stocker les instants en secondes UTC et présenter en Europe/Paris. Garder la date de séance dans le calendrier de sa place.
- **Ne pas confondre** estimation moyenne des analystes, prévision de l’entreprise, hypothèse personnelle et anticipation implicite du marché. Les deux premières peuvent diverger. La dernière n’est pas directement observable dans le flux actuel.
- **Trois états distincts** pour toute mesure : disponible, partielle avec couverture, indisponible avec motif. Zéro est une valeur. Une donnée ancienne conserve sa date. Aucun remplacement silencieux d’un pays, d’une devise, d’un indice ou d’un instrument.
- **Périmètre** : reprendre celui du Bilan, avec sa devise de référence et la même valorisation que la ligne affichée. Séparer devise des comptes, devise de cotation et devise du portefeuille. Un changement de place ne doit pas transformer un objectif en dollars en objectif en euros.
- **Coût et réseau** : démarrer sur le cache. Aucun appel réseau dans un calcul, pendant une frappe ou sur le chemin critique de la synchronisation Trade Republic. Actualisations groupées, une requête en vol par clé, délai maximal 15 s, respecter `Retry-After`, temporisation croissante bornée, aucune boucle sur 401/403. Un échec conserve la dernière observation valide. Afficher « Actualisé le… » et « Donnée du… » séparément.
- **Vie privée** : radar indépendant des titres détenus, activable dans les réglages. Expliquer les destinations avant activation. Aucun appel par portefeuille au fournisseur macro. Toute clé optionnelle va dans le coffre Windows existant. Ne pas réutiliser les cookies Trade Republic. Journaliser code d’erreur et identifiant de source, jamais une requête complète.
- **Versionnement** : aucune nouvelle donnée personnelle dans les exports, les notifications Windows, les prompts ou les sauvegardes partagées par défaut. Prévoir effacement local par dossier, avec confirmation explicite et transaction atomique. Un nettoyage du cache ne doit jamais effacer les hypothèses de l’utilisateur.

## 2. Fichiers et interfaces

Chemins relatifs à `app/`. Fichiers à créer indiqués par « nouveau ». Adapter les noms au dépôt au début du lot. Ne pas dupliquer les calculs déjà présents.

| Zone | Points d’entrée et travail |
|---|---|
| Collecte | `src-tauri/src/market/fundamentals.rs` et `market/resolver.rs` pour identifier la source retenue. Nouveau `market/macro_data.rs` pour les flux publics, `market/fund_import.rs` pour les fichiers de fonds. |
| Stockage | `src-tauri/src/db/mod.rs`, `db/repo.rs`, nouveaux `db/migrate_v5.sql` puis `db/migrate_v6.sql`. Isoler les nouvelles requêtes par thème si nécessaire. |
| Calcul | Étendre `domain/earnings.rs`, `lookthrough.rs`, `risk.rs`, `mirror.rs`. Nouveaux modules `scenarios.rs`, `macro_data.rs`, `stress.rs`, `convictions.rs`, `briefing.rs` sous `domain/`. Aucun accès réseau dans ces modules. |
| Commandes | Étendre `views/evenements.rs`, `views/miroir.rs`. Nouvelles vues Rust par chantier, déclarées dans les modules et le registre Tauri. Contrats TypeScript dans `src/api.ts`. |
| Écran | `src/ui/ficheView.ts`, `evenements.ts`, `dayPanel.ts`, `bilanView.ts`, `miroirView.ts`, `dashboardWidgets.ts`, `palette.ts`, `views.ts`, `src/main.ts`. Nouveaux composants dédiés. Reprendre `theme.css`, `etape4.css`, `etroit.css` et ajouter `etape5.css`. |
| IA | `src-tauri/src/ai/tools.rs`, `ai/prompts.rs`, `ai/analysis.rs` et `views/claude.rs`. Garder l’analyse technique existante et son contrat. Ajouter une action séparée. |
| Documentation | Nouveaux `docs/sources-etape5.md`, `docs/calculs-etape5.md`, cas fictifs et mesures. Actualiser le README et `NOUVEAUTES.md` à chaque livraison. |

Commandes proposées, en complément de `chart_events`, `agenda`, `why_moving` et `mirror_get` :

| Lecture ou calcul | Écriture explicite |
|---|---|
| `expectations_get(isin, periodEnd?)` | `expectations_import(rows, mode)` avec aperçu avant validation |
| `scenario_preview(input)`, `scenario_history(isin)` | `scenario_save(input, baseRevision)` |
| `macro_get(range)`, `calendar_get(from, to)` | `macro_refresh()`, `calendar_import(rows, mode)` |
| `exposure_get(scope, asOf)`, `stress_preview(scope, shocks)`, `stress_replay(scope, window)` | `fund_import(isin, asOf, rows, mode)` |
| `conviction_get(isin)`, `briefing_get(scope)` | `conviction_save(input, baseRevision)`, `review_save(input)` |

Contrats sérialisés en camelCase. Les lectures retournent la date, la source, les avertissements et les motifs d’absence avec les chiffres. Les écritures refusent une révision concurrente. Le serveur recalcule tout résultat à enregistrer. L’écran ignore une réponse tardive après changement de titre, de périmètre ou de saisie.

## 3. Base de données et migrations

État vérifié : `SCHEMA_VERSION = 4`. La clé de `market_documents` est `(source, symbol, topic)`. Une nouvelle réponse remplace la précédente. Elle ne constitue donc pas un historique. Ne pas changer cette table. Ajouter les migrations à la suite de v4, dans la transaction existante, y compris pour une installation neuve.

### 3.1 Version 5, lots 48 à 60

Notation : PK = clé primaire, FK = clé étrangère. Dates civiles ISO, instants UTC entiers, proportions de 0 à 1 sauf mention contraire. Montants personnels selon les conventions de précision du Bilan. Valider les valeurs finies côté Rust et contrôler les bornes aussi en SQL.

| Table proposée | Clé et contenu minimal |
|---|---|
| `estimate_observations` | PK entière, ISIN, source, symbole, fin de période, date prévue, date estimée ou confirmée, observé le, publié le si connu, devise, base comptable, BPA, CA, empreinte, origine manuelle ou flux. Unicité sur ISIN, source, symbole, période, instant et empreinte. Index de lecture par ISIN, période et instant décroissant. |
| `reported_observations` | Même identité et horodatage, date effective, BPA et CA réalisés, estimation historique fournie séparément, éventuelles marges et prévisions avec période cible. Révision ajoutée sans écraser la première publication. |
| `scenario_sets` | PK entière, ISIN, révision, date de calcul, échéance, devise, place, cours initial, date du cours, source, note. Unique ISIN et révision. |
| `scenario_cases` | FK ensemble avec suppression en cascade, code bas/central/haut, prix cible, probabilité en points de base entiers de 0 à 10 000, justification. PK ensemble et code. Vérifier les trois lignes et leur somme dans la transaction. |
| `macro_observations` | PK source, série, période, instant d’observation. Valeur, unité, fréquence, statut, date de publication si connue. Index série et période. Ne créer une nouvelle version que si la valeur ou le statut change. |
| `source_status` | PK source et jeu, dernier essai, dernier succès, prochain essai, code d’état, ETag si disponible. Distinguer réponse valide vide et panne. |
| `macro_events` | PK source et UID, type, zone, date locale, fuseau, instant UTC facultatif, précision, dernière modification, état prévu/reporté/annulé, URL officielle. |
| `fund_snapshots` et `fund_components` | En-tête par fonds, source, date d’effet et empreinte, type physique/indice/panier de garantie, devise et couverture. Lignes par FK et numéro, ISIN éventuel, identifiant émetteur validé, poids, nature, état du rapprochement. Conserver la part non identifiée. |

Importer le cache existant une seule fois après migration, de façon idempotente et seulement pour les données dont la conservation est permise. Utiliser son vrai `fetched_at`, jamais l’heure de migration. Exclure les correspondances ambiguës. Ne jamais écrire une estimation postérieure comme si elle était antérieure. Prévoir une reprise après interruption et un compteur des exclusions.

### 3.2 Version 6, seconde livraison

- `conviction_versions` : PK entière, ISIN, révision, création, horizon, thèse, contre-thèse, état, lien facultatif vers un scénario. Lien supprimable sans perdre le texte. Une version validée reste immuable.
- `conviction_checks` : FK version, identifiant stable du critère, texte, mesure facultative, unité, seuil, sens, nombre de périodes et source requise.
- `conviction_reviews` : FK critère, instant, état, observation datée, motif et validation humaine. Conserver la référence aux faits même si le cache tourne.
- Miroir et briefing sont d’abord des vues calculées. Éviter une seconde copie des transactions. Conserver seulement la préférence de période ou le dernier instant de lecture si utile.

Tester v0, v1, v2, v3, v4 vers v5 puis v6, réouverture, rollback sur contrainte et refus d’une base plus récente que le programme. Une migration en échec ne doit pas avancer `user_version`. Vérifier intégrité, clés étrangères, alertes, dessins, préférences et anciennes analyses. Documenter la restauration d’une copie locale cohérente SQLite avant toute recette avec données personnelles.

## 4. Sources de données et faisabilité

Étude du 14 décembre 2026. Les liens ci-dessous permettent de refaire les contrôles. Les essais réseau ont porté sur quatre requêtes publiques sans identifiant de compte. Les autres conclusions reposent sur les relevés du projet ou sur la documentation citée. Aucun abonnement essayé. Ne pas inscrire un tarif ou un quota non vérifié dans l’application.

### 4.1 Résultats, consensus et fondamentaux

| Source et niveau de preuve | Données utilisables | Décision |
|---|---|---|
| Trade Republic, relevés du projet dans [les correspondances](app/docs/yahoo-correspondances.md) | `stockDetails`, dates de résultats, dividendes, assemblées. Données disponibles selon instrument. | Conserver les dates et l’agenda actuels. Aucune hypothèse de consensus historique fourni par TR. L’accès reste non officiel. |
| Yahoo Finance, relevés locaux du 3 décembre et [code actuel](app/src-tauri/src/market/fundamentals.rs) | `earningsHistory`, `earnings`, `calendarEvents`, `assetProfile`. Quatre trimestres dans les exemples, BPA réalisé et attendu, CA réalisé, prochaine estimation de CA et BPA. Cache de 24 h. | Compatibilité avec l’existant. Les [conditions Yahoo](https://legal.yahoo.com/ie/fr/yahoo/terms/otos/index.html) encadrent la collecte automatisée. Ne pas étendre la collecte ou l’archivage sans autorisation applicable. Ne pas promettre un service pérenne. |
| [Financial Modeling Prep](https://site.financialmodelingprep.com/how-to/fmp-api-trading-edge-mastering-earnings-surprises-and-calendar-data), [offres calendriers](https://site.financialmodelingprep.com/datasets/calendars), documentées | Champs `epsActual`, `epsEstimated`, `revenueActual`, `revenueEstimated`, date et symbole. | Candidat pour compléter les trimestres passés. Clé et offre à vérifier sur actions US, Euronext et cotations multiples. Un historique livré aujourd’hui ne prouve pas quand chaque estimation était connue. Tester avant tout achat. |
| [Alpha Vantage](https://www.alphavantage.co/documentation/), documentation | Fonctions `EARNINGS` et `EARNINGS_ESTIMATES` à qualifier séparément, révisions et estimations selon couverture. | Alternative avec clé. Tester la présence réelle des périodes, du CA, des devises et les droits de conservation. Ne pas mélanger le BPA d’un fournisseur avec l’attendu d’un autre sans base comparable. |
| [SEC EDGAR Company Facts](https://www.sec.gov/search-filings/edgar-application-programming-interfaces), documentation | `https://data.sec.gov/api/xbrl/companyfacts/CIK##########.json`, comptes XBRL publiés par les déclarants, dates de dépôt, unités et périodes. | Extension pour CA, bénéfice, marge et flux de trésorerie historiques. Résoudre ISIN vers CIK et contrôler le déposant. Respecter les règles d’accès SEC. Pas de consensus ni de prévisions de direction garantis. |
| Communiqués de résultats des émetteurs, saisie locale | Prévisions de CA ou de marge, bornes, période, méthode comptable et URL. | Solution utilisable pour la France et les États-Unis. Saisie avec lien, date et unité. Jamais de chiffre inventé à partir d’un titre de presse. |

**Contrat minimal réellement livrable** — Import local UTF-8 avec aperçu, fichier au format propre à Vigie, dates ISO, séparateur point-virgule et décimales au point. Exemple fictif :

```csv
isin;symbol;period_end;event_day;observed_at;kind;currency;basis;eps;revenue;source
US0000000002;DEMO;2026-09-30;2026-10-22;2026-10-20T14:00:00Z;estimate;USD;adjusted;1.20;1000000000;demo
US0000000002;DEMO;2026-09-30;2026-10-22;2026-10-22T21:00:00Z;actual;USD;adjusted;1.32;980000000;demo
```

Conserver séparément instant d’import et instant déclaré dans le fichier. Une date déclarée par l’utilisateur porte la mention « historique importé ». Pas de promotion automatique en observation de Vigie. Valider chaque ligne, signaler les erreurs par numéro, apercevoir les doublons, annuler sans écriture. Un import sans autorisation de réutilisation n’est pas un moyen de contourner un contrat fournisseur.

**Essai comparatif à réaliser avant de retenir un fournisseur** — Panel public fixe, sans lien avec le portefeuille : TSLA, TTE.PA, AIR.PA, TL0.DE, une entreprise à exercice décalé, une société déficitaire et un titre à publication semestrielle. Rechercher huit périodes, noter le nombre de correspondances exactes, la couverture de chaque champ, la distinction GAAP/ajusté, les divisions d’actions, le délai après annonce, la date d’observation disponible, le prix du plan nécessaire et les droits de cache. Comparer à deux communiqués officiels par marché. Écarter une source qui attribue une mauvaise période sans moyen de la détecter. Publier le bilan technique, sans données sous licence.

### 4.2 Radar prioritaire, flux effectivement essayés

| Requête reproductible | Réponse observée | Interprétation et cadence |
|---|---|---|
| [Trésor américain, janvier 2026](https://home.treasury.gov/resource-center/data-chart-center/interest-rates/pages/xml?data=daily_treasury_yield_curve&field_tdr_date_value_month=202601) · [documentation](https://home.treasury.gov/treasury-daily-interest-rate-xml-feed) | HTTP 200, XML Atom, `NEW_DATE`, `BC_2YEAR`, `BC_10YEAR`. Le 02/01/2026, 3,47 et 4,19. | Rendements annuels en %, écart +72 pb. Date américaine sans conversion de minuit. Paramètre AAAAMM. Lire aussi les autres maturités présentes pour la courbe. Actualisation quotidienne. |
| [BCE, EUR/USD](https://data-api.ecb.europa.eu/service/data/EXR/D.USD.EUR.SP00.A?lastNObservations=2&format=csvdata) · [API](https://data.ecb.europa.eu/help/api/data-examples) | HTTP 200, CSV, `KEY`, `TIME_PERIOD`, `OBS_VALUE`, `OBS_STATUS`. | USD pour 1 EUR, référence quotidienne. Ne pas inverser le sens. Pas de cours intrajournalier. |
| [BCE, France et Allemagne](https://data-api.ecb.europa.eu/service/data/IRS/M.FR+DE.L.L40.CI.0000.EUR.N.Z?lastNObservations=2&format=csvdata) · [définition](https://data.ecb.europa.eu/data/datasets/IRS/IRS.M.FR.L.L40.CI.0000.EUR.N.Z) | HTTP 200, deux observations par pays. Clés `IRS.M.FR.L.L40.CI.0000.EUR.N.Z` et équivalent DE, périodes AAAA-MM. | Taux longs de convergence à 10 ans, **mensuels**. Libellé « France / Allemagne · 10 ans · mensuel ». Écart calculé sur le même mois, jamais présenté comme écart instantané OAT/Bund. |
| [BLS, calendrier ICS](https://www.bls.gov/schedule/news_release/bls.ics) · [calendrier officiel](https://www.bls.gov/schedule/2026/12_sched.htm) | HTTP 403 lors de l’essai malgré le lien officiel. Cause non établie. | Ne pas dépendre de ce flux. Ouvrir le calendrier dans le navigateur ou importer un fichier obtenu par l’utilisateur. Ne pas contourner le refus. |

Les trois flux de séries ont répondu sans clé. Pour la BCE, respecter la [politique de réutilisation du SEBC](https://www.ecb.europa.eu/stats/ecb_statistics/governance_and_quality_framework/html/usage_policy.en.html), identifier les séries de tiers et mentionner les transformations de Vigie. Le test porte sur le format et l’accès ponctuel. La profondeur historique et la disponibilité continue restent à mesurer.

Utiliser les dépendances déjà déclarées dans `Cargo.toml` : `reqwest`, `csv`, `quick-xml`, `chrono`, `chrono-tz`. Lire les colonnes par nom, respecter les champs CSV entre guillemets, les espaces de noms XML et les valeurs nulles. Tester une colonne ajoutée, un document HTML renvoyé en 200, une maturité absente, une correction de mois et une réponse tronquée. Aucune écriture partielle si le document est invalide.

### 4.3 Radar étendu et calendrier

| Besoin | Source documentée | Décision et repli |
|---|---|---|
| Taux nationaux quotidiens | [Banque de France, exemple CNO-TEC](https://www.banque-france.fr/fr/statistiques/taux-et-cours/indices-obligataires-2026-09-14), [courbes BCE](https://data.ecb.europa.eu/methodology/yield-curves) | Le TEC est une échéance constante théorique. Une courbe zone euro ne remplace ni la France ni l’Allemagne. N’activer le couple quotidien qu’avec deux séries comparables et autorisées. Conserver le mensuel entre-temps. |
| VIX | [Cboe, clôtures historiques](https://www.cboe.com/tradable_products/vix/vix_historical_data) | Vérifier les droits pour l’application distribuée. Unité en points d’indice. À défaut, lien Cboe. La volatilité réalisée locale reste distincte. |
| Brent | [EIA, série RBRTE](https://www.eia.gov/opendata/browser/petroleum/pri/spt?data=value&facets=series&frequency=daily&series=RBRTE%3B) | Connecteur facultatif avec clé EIA, USD/baril au comptant, délai de publication à mesurer. Ne pas substituer un contrat à terme. |
| Or | [LBMA, prix des métaux](https://www.lbma.org.uk/prices-and-data/lbma-precious-metal-prices) | Vérifier la licence de l’indice, l’heure du fixing et l’unité USD/once troy. Sinon lien officiel ou cours d’un instrument identifié comme tel. |
| Crédit à haut rendement | [ICE BofA via FRED](https://fred.stlouisfed.org/series/BAMLH0A0HYM2), [conditions API FRED](https://fred.stlouisfed.org/docs/api/terms_of_use.html) | Série candidate en points de pourcentage. Vérifier droits ICE, clé et restrictions de stockage FRED avant intégration. Lien seul en attendant. Aucun miroir automatique. |
| Fed et BCE | [FOMC](https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm), [Conseil des gouverneurs](https://www.ecb.europa.eu/press/calendars/mgcgc/html/index.en.html) | Calendriers officiels. Retenir la date de décision, distinguer conférence, compte rendu et réunion non monétaire. Première version avec dates vérifiées et sourcées ou liens dynamiques. |
| Inflation et emploi | [BLS](https://www.bls.gov/schedule/), [Eurostat](https://ec.europa.eu/eurostat/news/euro-indicators/release-calendar), [abonnement ICS](https://ec.europa.eu/eurostat/subscribe/ics.format) | CPI, emploi américain, IPCH flash et définitif, chômage zone euro. Distinguer calendrier de publication et chiffres économiques. Aucun consensus déduit d’un agenda. |

Pour les événements sans flux stable, conserver un fichier local daté avec source et fin de couverture. Après cette date indiquer « Calendrier à actualiser ». En import ICS, gérer les lignes repliées, UID, SEQUENCE, TZID, UTC, journées entières et annulations. Ne pas exécuter de pièce jointe ni suivre de lien contenu dans le fichier. Si une récurrence ne peut pas être traitée, la signaler. Évaluer une bibliothèque maintenue avant de coder un parseur complet. Fournir en parallèle un import CSV simple et les liens officiels.

### 4.4 ETF, cours et opérations

- [Relevés du projet](app/docs/yahoo-correspondances.md) : `topHoldings.holdings` fournit des lignes partielles. Dans [lookthrough.rs](app/src-tauri/src/domain/lookthrough.rs), `FundLine` contient symbole, nom et poids de 0 à 1. Pas d’ISIN garanti ni de date de composition garantie. Les références géographiques ajoutées en 0.7.3 restent réservées à leur fonction actuelle.
- [iShares Core MSCI World](https://www.ishares.com/uk/individual/en/products/251882/?siteEntryPassthrough=true&switchLocale=y) : tableau documenté avec ISIN et poids en %. Candidat au premier import de composition physique. Qualifier le fichier téléchargé, la date, la part exacte et les droits avant toute automatisation. Comparer avec un [fonds à réplication synthétique](https://www.ishares.com/uk/individual/en/products/335184/ishares-msci-world-swap-ucits-etf?siteEntryPassthrough=true&switchLocale=y). Un panier de substitution ne décrit pas l’exposition économique d’un swap.
- Pour chaque autre émetteur, dont Amundi, démarrer par un format local normalisé `fund_isin;as_of;exposure_kind;component_isin;name;weight_pct`. Ne pas déduire une API universelle d’un fichier iShares. Tester une part couverte, un fonds synthétique, du cash et des dérivés. Si seule une composition d’indice autorisée est disponible, la présenter comme approximation séparée.
- Cours : réutiliser `market/candles.rs`, les sources et le sélecteur de place du graphique, les flux de `domain/perf.rs` et les comparateurs existants. Auditer sur chaque fenêtre les dates de début, divisions, distributions, devises et ajustements. Un cours brut ne devient pas un rendement dividendes réinvestis.
- Opérations : Trade Republic et base locale uniquement. Reprendre les mouvements, frais et changements de quantité déjà traités par `domain/positions.rs`, `perf.rs`, `costs.rs` et `mirror.rs`. Ne pas importer de transactions chez un tiers.

## 5. Écran, comportement et calculs

### 5.1 Attentes du marché — priorité 1

**Parcours.** Dans la fiche d’une action, placer « Attentes et résultats » près des résultats existants. La bulle E, l’agenda du Bilan et « Pourquoi ? » ouvrent la même période. Ne pas surcharger le graphique. Sélecteur de période, date de publication, statut provisoire ou confirmé, dernière mise à jour et lien vers la source. Pour un ETF ou une crypto, ne pas afficher de BPA artificiel.

**Avant publication.** Dès qu’une réponse autorisée est reçue par `update_fundamentals`, traiter la réponse validée et l’écriture du cache dans la même transaction. Ne pas attendre l’ouverture de la fiche pour conserver une observation disponible. Si une ancienne réponse valide est encore dans le cache, l’évaluer avant son remplacement. Ne pas archiver `{}`, une erreur ou une donnée vide comme une révision. Conserver les changements A → B → A. Un rafraîchissement identique met à jour le statut de collecte. Ne pas multiplier les appels par écran.

Lire les chemins déjà relevés : `earnings.earningsChart.currentPeriodEndDate.fmt`, `calendarEvents.earnings.earningsAverage.raw`, `revenueAverage.raw`, `earningsDate[0].raw`, `isEarningsDateEstimate`, `earnings.financialCurrency`. Pour le passé, reprendre le parseur de [earnings.rs](app/src-tauri/src/domain/earnings.rs). Ne jamais faire correspondre deux tableaux par leur seul indice. Tester les exercices décalés. Si la fin de période est inconnue, garder l’annonce dans l’agenda sans calcul d’écart automatique.

**Au moment des résultats.**

1. Identifier le titre économique, la période fiscale exacte, la durée (trimestre, semestre, exercice), l’unité et la base du chiffre. Un changement de ticker, une ADR ou une division exige un facteur vérifié. À défaut, suspendre la comparaison concernée.
2. Choisir la dernière estimation admissible strictement antérieure à l’annonce effective. Si seule la date est connue, prendre au plus la veille dans le fuseau de publication connu. Si le fuseau est incertain, écarter les observations ambiguës. Une date prévisionnelle reportée ne détermine pas seule la coupure. Sans date réelle fiable, afficher « Chronologie non vérifiée ».
3. Distinguer « observé avant publication », « historique fourni », « importé » et « estimation personnelle ». Ne pas remplacer un attendu local par une valeur rétrospective. En cas de conflit, exposer les deux valeurs et leur provenance. Le rapprochement actuel à sept jours concerne les dates d’événements, jamais l’identité d’un trimestre.
4. Comparer au premier réalisé disponible. Montrer les retraitements ultérieurs à part. Conserver le CA attendu quand le fournisseur passe au trimestre suivant. Ne pas combler les périodes antérieures au début du suivi.
5. Pour les perspectives de la direction, rapprocher la période **future** visée du consensus de même horizon connu au moment de l’annonce. Afficher la fourchette originale. Si le consensus tombe dedans, l’indiquer. Aucun milieu de fourchette présenté comme prévision officielle.

**Présentation** — Colonnes « Indicateur / Attendu / Publié / Écart / Source ». BPA par action, CA en unités lisibles, marge en points de pourcentage. Sous le tableau, mini-courbe des révisions, première et dernière observations, nombre de relevés et date du plus récent. Si une seule valeur, indiquer « Suivi commencé le… ». Les révisions à 7, 30 et 90 jours utilisent le dernier relevé connu à la borne, avec sa date réelle. Sans antériorité, laisser vide.

- Surprise en % = `100 × (publié − attendu) / |attendu|`. Si attendu nul, écart absolu seulement. Exemple : −0,80 contre −1,00 donne +20 %. Une marge de 73 % contre 75 % donne −2 points.
- Préserver `reaction_pct` existant : dernière clôture terminée avant le jour de publication à première clôture terminée après. Afficher les deux dates. Ne pas l’appeler variation instantanée. Ajouter éventuellement J+5 et J+20 **séances** à partir de la même base.
- Réaction relative en points = variation du titre moins variation du comparateur sur les mêmes bornes, même devise et même convention d’ajustement. Si l’un des cours manque ou si l’intervalle est incohérent, ne pas décaler une seule série. Afficher le comparateur choisi. Une baisse de 7 % contre 3 % donne −4 points.
- « Pourquoi ? » montre séparément mouvement du marché, écart propre au titre, résultats, autres événements et articles datés. L’actuel `why_moving` regarde les événements à ±1 jour et jusqu’à cinq titres de presse des dernières 48 h. Conserver les actualités facultatives. Une simultanéité n’établit pas une cause. Une publication à venir ne peut pas être décrite comme déjà publiée.

**Recette.** Avec le CSV du § 4.1 : BPA +10 %, CA −2 %. Ajouter une estimation après publication, une révision du réalisé et le prochain trimestre. Le premier tableau reste identique après redémarrage. Vérifier aussi un BPA négatif, une estimation à zéro, un week-end, une publication après clôture, une annonce anticipée et une devise incompatible.

### 5.2 Fondamentaux et perspectives — complément de la priorité 1

À partir des seules données comparables, afficher évolution du CA et du BPA sur un an, marge brute, marge opérationnelle et flux de trésorerie disponible. Chaque indicateur peut être absent indépendamment. Il faut le même trimestre un an auparavant. Avec quatre trimestres seuls, ne pas déduire une croissance annuelle du dernier trimestre par rapport au premier.

Pour EDGAR, vérifier entité, unité, balises, dates de début et fin, formulaire, accession, date de dépôt et retraitements. Distinguer flux trimestriel, cumul depuis janvier et stock de fin de période. Ne déduire un trimestre par différence que si les deux cumuls sont compatibles. Marge brute = résultat brut / CA, marge opérationnelle = résultat opérationnel / CA, seulement pour CA positif. Flux disponible simplifié = flux opérationnel diminué des dépenses d’investissement payées, celles-ci normalisées en sortie positive. Indiquer cette définition. Masquer un ratio inadapté au secteur ou non vérifiable.

Extension de valorisation sur actions : permettre de construire chaque cible avec un BPA futur positif saisi et un multiple choisi pour l’échéance. Montrer les deux hypothèses, leur produit et le multiple implicite au prix actuel. Supporter la saisie directe du prix si le BPA est négatif ou si l’actif ne s’y prête pas. Ne jamais présenter un multiple choisi comme un consensus.

### 5.3 Scénarios — priorité 3

**Parcours.** Fiche → « Scénarios ». Accessible pour une action, un ETF ou une crypto cotée. Séparer « Mes hypothèses » des scénarios techniques générés par Claude. Proposer une échéance modifiable à 12 mois. Trois lignes « Pessimiste », « Central », « Optimiste », chacune avec prix final, probabilité, variation calculée et justification facultative. Aucun prix prérempli présenté comme prévision. Un bouton « Essayer un exemple » ouvre un exemple isolé non enregistré.

**Interactions.** Champs compatibles virgule française et clavier, curseurs facultatifs synchronisés, somme visible en permanence. Si le total diffère de 100 %, expliquer l’écart, suspendre le résultat et l’enregistrement. Ne pas renormaliser. Afficher une bande horizontale des trois prix avec repères du cours et de la moyenne, accompagnée du tableau accessible. Sous la bande, « Et si le cours changeait ? » permet de déplacer le cours de référence sans changer les cibles ni écrire dans la base.

**Contrat de calcul.** Pour un cours P strictement positif, trois prix finaux finis supérieurs ou égaux à zéro et ordonnés, trois probabilités p de somme 1 et une échéance commune :

- valeur moyenne V = somme des `p × prix final` ;
- rendement espéré à l’échéance = `100 × (V / P − 1)` ;
- probabilité supposée de perte = somme des p pour lesquels le prix final est strictement inférieur à P ;
- baisse du scénario bas = `100 × (prix bas / P − 1)` si négative. Si le résultat est positif, écrire « Les trois scénarios sont au-dessus du cours » en traitant l’égalité à part ;
- afficher l’écart de chaque scénario à P. La perte du scénario bas ne borne pas la perte réelle. Aucune annualisation implicite, dividende, fiscalité, variation de change ou frais inclus. Indiquer « Variation de prix uniquement » ;
- afficher V comme cours où l’espérance de variation devient nulle, sans le qualifier de juste prix. Sans cours récent, autoriser une référence manuelle clairement marquée. Si le marché est fermé, dater la dernière cotation.

**Mémoire.** Enregistrer l’instant, le cours, la devise et les hypothèses initiales. Après changement du prix, juxtaposer « À la création » et « Aujourd’hui ». Seule l’action « Enregistrer une nouvelle version » crée une révision. À échéance, figer le constat sur la première clôture disponible à partir de cette date, en indiquant le décalage. En cas de division non traitée, bloquer la comparaison. Une nouvelle échéance crée un nouveau jeu.

**Recette chiffrée.** 80 à 20 %, 120 à 50 %, 150 à 30 %. V = 121. À 100, rendement +21 % et probabilité de perte 20 %. À 140, rendement −13,57 % et probabilité de perte 70 %. À 120, le cas central est à l’équilibre. Tester aussi 0, 100 %, cibles identiques, total 99,99 %, saisie vide, prix nul, autre devise et rechargement. Tout fonctionne sans fournisseur externe à partir d’un cours saisi.

### 5.4 Marchés — priorité 4

**Interface.** Ajouter « Marchés » dans la navigation et la palette sans déplacer les raccourcis existants. Tuiles facultatives dans le tableau de bord, sans modifier la grille sauvegardée. Quatre sections repliables : « Taux », « Devises et matières premières », « Volatilité et crédit », « Calendrier ». Pour les flux conditionnels, proposer un lien dans les réglages plutôt que des tuiles vides.

**Collecte.** Charger d’abord le cache. Au premier accès activé, viser 13 mois de données quotidiennes et 36 mois de mensuelles. Pour le Trésor, utiliser les requêtes annuelles documentées après test, puis les mois récents. Pour la BCE, filtrer par période. Revoir la période précédente au changement de mois pour les corrections. Pas de nouvelle tentative automatique avant 24 h après succès. Si aucun flux n’est activé, zéro appel. L’utilisateur peut actualiser sous réserve des limites du fournisseur.

**Lecture.** Valeur, unité, date réelle, variation, source et mini-courbe. Choix 1 mois, 3 mois, 1 an. Utiliser la dernière observation au plus tard à la date recherchée, en montrant ses dates. Au-delà de sept jours de décalage pour le quotidien ou d’un mois manquant pour le mensuel, signaler le trou et ne pas tracer de continuité fictive. Avertissement de fraîcheur proposé après 5 jours civils pour le quotidien et 45 jours après fin de période pour le mensuel, réglable par série.

- Taux en %, mouvement en points de base : `100 × (taux final − taux initial)`. Courbe US : maturités disponibles à date commune, sans interpolation cachée. Pente 10 ans moins 2 ans. France moins Allemagne sur le dernier mois commun. Représenter zéro sur les écarts.
- Devises, or et Brent en variation relative. VIX en points. Crédit en pb après contrôle de l’unité source. Aucune somme de séries hétérogènes.
- Agenda à 30 jours avec filtres US, zone euro et entreprises du portefeuille. Heures en France, fuseau d’origine dans le détail. Tester les semaines où les États-Unis et l’Europe changent d’heure à des dates différentes. À défaut d’heure, afficher « Heure à confirmer ». Préserver les événements d’entreprise si le calendrier externe échoue.
- **Sensibilité facultative.** Aligner les rendements hebdomadaires du portefeuille corrigés des apports sur les variations hebdomadaires du 10 ans US, sur 52 semaines. Au moins 40 paires, variance non nulle, dates et nombre de paires visibles. Pente descriptive en points de rendement pour +100 pb, corrélation et période. Tester aussi une fenêtre courte en sens opposé. En cas d’instabilité l’indiquer. Ne pas injecter cette pente dans un stress automatique ni la présenter comme une prévision.

**Recette.** Rejouer les quatre résultats du § 4.2, puis le dernier jour d’un mois, un lundi férié, un changement d’année, une révision, une panne et un redémarrage hors ligne. Une panne BLS laisse les autres sections consultables. Aucun faux « Aucun événement » quand la couverture est inconnue.

### 5.5 Risque et simulations de crise — priorité 5

**Point d’entrée.** Bilan → Risque → « Et si ? ». Conserver les mesures historiques de [risk.rs](app/src-tauri/src/domain/risk.rs). La contribution au bêta existante ne mesure pas une perte en euros. Nouveau panneau avec périmètre, date de valorisation, capital retenu, liquidités incluses ou exclues, couverture, hypothèses et bouton de remise à zéro.

**A. Choc simple.** Sélecteur par ligne, émetteur, secteur, classe d’actifs ou ensemble des actifs investis. Accepter une baisse jusqu’à −100 % sur une ligne longue sans levier. Une hausse est possible. Refuser les valeurs non finies ou un instrument non modélisé. Variation en euros = somme des valeurs exposées multipliées par leurs chocs signés en fraction. Impact en % = variation / valeur du périmètre × 100 si le dénominateur est positif. Liquidités inchangées sauf hypothèse explicite. Valorisation incomplète : bloquer le total exhaustif et montrer le sous-total connu.

**B. Exposition à travers les ETF.**

1. Partir de la valeur de chaque ligne détenue à la date du calcul. Pour une action en direct, attribuer sa valeur une fois. Pour un fonds, multiplier sa valeur par le poids de chaque composant vérifié. Un poids CSV de 4 signifie 0,04 après conversion. Les poids internes du module actuel sont déjà des fractions.
2. Regrouper d’abord par ISIN. Regrouper plusieurs classes, ADR ou filiales par émetteur uniquement à partir d’une correspondance documentée. Un symbole seul, un libellé ressemblant ou une référence géographique ne suffisent pas. Afficher les ambiguïtés et permettre une correction locale traçable.
3. Prendre la dernière composition admissible à la date étudiée. Afficher date d’effet et âge. Si la date manque, séparer l’aperçu indicatif du calcul vérifié. Pour un fonds physique simple, conserver le résidu inconnu sans renormaliser. Refuser les poids négatifs ou un total supérieur à 100 % au-delà d’une tolérance documentée d’arrondi de 0,1 point. Si le dépassement est dans la tolérance, signaler l’ajustement et conserver les poids bruts.
4. Fonds synthétique : panier de garantie exclu. Seule une composition économique documentée est utilisable, identifiée comme approximation pour un indice. Fonds de fonds, dérivés, levier et positions inverses restent non ventilés dans cette version. Maintenir le choc direct sur la part cotée lorsqu’il est pertinent.
5. Montrer « direct », « via chaque fonds », « total identifié », « part non ventilée » et « date ». La couverture est la fraction de valeur dont le contenu est classable pour **cette** question. Un ETF peut être couvert par secteur et inconnu par entreprise. Le reste n’est jamais déclaré sans exposition.

**C. Chocs combinés.** Travailler sur des fractions disjointes du portefeuille. Si un choc vise un fonds entier et un autre ses composantes, signaler le conflit et demander de choisir le niveau. Pour le même euro touché par secteur et entreprise, montrer un aperçu et appliquer la règle explicite « le plus précis remplace le général » : ligne ou émetteur, puis secteur, puis classe, puis global. Deux règles incompatibles au même niveau bloquent le calcul. Ne pas additionner deux fois les baisses. Pour une hypothèse de change distincte et une exposition non couverte documentée, composer `(1 + rendement local) × (1 + variation de la valeur en EUR de la devise) − 1`. Une devise de cotation seule ne prouve pas l’exposition de change.

**D. Résultat.** Afficher capital initial, variation signée en euros et %, capital simulé, contributions principales, résidu inconnu, hypothèses et exclusions. Tableau triable pour retrouver les sources de la variation. Un choc limité aux expositions identifiées porte la mention « Impact sur la part identifiée, reste inchangé par hypothèse ». Ne pas le présenter comme perte maximale ni comme risque probabilisé.

| Cas fictif indépendant sur 50 000 € entièrement investis | Résultat requis |
|---|---|
| Ligne de 15 % à −30 % | −2 250 €, −4,5 % |
| Secteur de 40 % à −20 % | −4 000 €, −8 % |
| Crypto de 8 % à −50 % | −2 000 €, −4 % |
| Toutes les lignes à −15 % | −7 500 €, −15 % |
| Émetteur en direct 8 %, plus 2,4 %, 3,1 % et 1,8 % via trois fonds, choc −30 % | 15,3 % identifiés, −2 295 €, −4,59 % |
| 10 000 € de liquidités incluses et 40 000 € investis à −15 % | −6 000 €, −12 % du total |

### 5.6 Relecture historique et crises hypothétiques

Séparer « Rejouer une période » et « Construire un choc ». Proposer comme fenêtres de test l’année civile 2008, du 19 février au 23 mars 2020 et l’année civile 2022. Ces bornes sont des conventions modifiables. Ne pas les décrire comme des points extrêmes calculés. Correction technologique et crise énergétique sont des scénarios manuels sans amplitude imposée.

- Question affichée : « Qu’aurait donné la composition actuelle sur cette période ? ». Utiliser les poids actuels figés au départ et les rendements cumulés de chaque ligne, sans rééquilibrage. Comparer à part la performance réellement vécue si le compte existait et si les flux sont connus.
- Employer des bornes de séance explicites, la même convention de distribution et le change historique. Si les cours sont déjà en euros, ne pas reconvertir. Indiquer les opérations sur titres non résolues. Pour une part d’ETF disposant de cours historiques, utiliser son cours, sans lui ajouter à nouveau ses composants.
- Titre créé après 2008, prix absent, trou excessif ou base incompatible : afficher la valeur et le poids exclus. Ne jamais appliquer rétroactivement une composition récente. Un indice de substitution est optionnel, nommé, accepté explicitement et présenté dans un résultat séparé.
- Exemple : 60 % couverts à −20 % donnent une contribution de −12 points du portefeuille et 40 % inconnus. Montrer ces deux valeurs. Sans couverture totale, ne pas afficher « Le portefeuille aurait perdu 12 % ». Aucune donnée exploitable : proposer le choc manuel.
- Vérifier les dates et l’ajustement avant de rendre un préréglage disponible. Sans série complète, le simulateur direct du § 5.5 reste la fonction principale.

### 5.7 Ma conviction — amélioration 2

Onglet personnel de la fiche. À la première ouverture, quatre questions : « Pourquoi cet actif ? », « Sur quel horizon ? », « Quel est le meilleur argument contraire ? », « Quel fait te ferait changer d’avis ? ». Ajouter des critères observables, une prochaine revue facultative et un lien vers une version des scénarios. Brouillon modifiable, puis validation explicite. Une révision conserve le texte précédent et le motif du changement.

- Action : croissance, marges, avantage concurrentiel, dépendances. ETF : indice, réplication, frais, écart de suivi et rôle dans le portefeuille. Crypto : hypothèses personnelles, usage, liquidité et risques spécifiques. N’afficher que les données effectivement disponibles.
- Un critère peut être qualitatif ou mesurable. Exemple fictif : « marge opérationnelle sous 15 % pendant deux trimestres comparables ». Une période absente ne permet pas de confirmer deux trimestres consécutifs. Conserver la règle et le résultat observé séparément.
- États : confirmé, à surveiller, contredit, données insuffisantes. Une nouvelle publication invite à réexaminer. Elle ne modifie pas automatiquement la conviction validée. Une simple chute du prix ne réfute aucune hypothèse fondamentale à elle seule.
- Dans « Pourquoi ? », ajouter « Depuis ta dernière revue » avec faits nouveaux et dates. Dans Miroir, retrouver la version qui existait à la date d’une décision. Aucune attribution rétroactive de conviction à une ancienne opération.
- Recette : deux révisions, un résultat corrigé et un critère sans source. Retrouver la version initiale, comparer les changements, masquer les textes en mode discret et vérifier l’effacement ciblé.

### 5.8 Miroir — amélioration 6

**Unité retenue.** Un cycle par compte et ISIN commence au passage de quantité nulle à positive et finit au retour à zéro selon la précision de l’instrument. Les achats successifs et ventes partielles font partie du même cycle. Deux comptes ne se compensent pas. Afficher séparément les cycles ouverts, les transferts non valorisables et les historiques incomplets. Ne pas altérer les mesures existantes calculées par vente.

**Résultat du cycle** = encaissements des ventes moins décaissements d’achat, nets des frais attribuables comptés une seule fois. Contrôler si les flux sont déjà nets. Montrer les distributions attribuables à part et une variante avec revenus si leur couverture est complète. Exclure fiscalité personnelle et frais non attribuables en l’indiquant. Une division modifie les quantités, jamais le résultat par elle-même. Si prix de revient ou change manque, expliquer l’exclusion.

Pour N cycles complets, G somme des gains positifs et L somme des pertes en valeur absolue :

| Indicateur | Définition |
|---|---|
| Réussite | cycles positifs / N, cycles nuls affichés à part et inclus dans N |
| Gain moyen et perte moyenne | G / nombre de gains et −L / nombre de pertes |
| Rapport gain/perte | gain moyen / valeur absolue de la perte moyenne |
| Espérance historique | (G − L) / N, en euros par cycle |
| Facteur de profit | G / L. Sans perte, indiquer « Aucune perte observée » |
| Contexte | médiane, durées, montants engagés, dates et nombre d’exclus |

Ne pas calculer un ratio dont le dénominateur est nul. Reprendre le seuil actuel de cinq observations de Miroir, afficher l’effectif et rappeler la fragilité des petits échantillons. Ne pas assimiler cette moyenne au rendement futur. Tests : 80 gains de 100 € et 20 pertes de 500 € donnent −2 000 €. 40 gains de 300 € et 60 pertes de 100 € donnent +6 000 €. Avec 28 gains de 245 € et 20 pertes de 165 €, moyenne 74,17 € et facteur 2,08.

**Biais et comparaison passive.** Prolonger les horizons existants à 1, 3, 6 et 12 mois. Comparer les achats après hausse, les renforcements en baisse, les ventes et les autres achats sur les mêmes horizons et face au même comparateur. Pour les périodes agitées, définir le groupe avant de mesurer, par exemple baisse de l’indice d’au moins 10 % depuis son sommet des 60 séances précédentes. Classer la conviction uniquement si elle était enregistrée avant l’opération. Afficher effectifs, médianes, données manquantes et horizons encore ouverts. Aucun lien causal affirmé.

Pour la référence passive, rejouer les **flux externes** aux mêmes dates avec un indice ou ETF choisi, même devise et distributions comparables. Les ventes et achats internes ne sont pas de nouveaux apports. Documenter traitement des jours fermés, frais, fractions et retraits supérieurs à la valeur simulée. Afficher séparément actions individuelles et ETF avec des rendements corrigés des flux entre catégories. À défaut de données comparables, expliquer quelle série manque.

### 5.9 Contre-analyse — amélioration 7

Action facultative « Qu’est-ce que je pourrais avoir mal compris ? » dans la fiche et le panneau assistant. Construire localement un dossier structuré d’observations autorisées, chacune avec identifiant, date, origine, unité et éventuelle limite. Afficher un aperçu de ce qui partirait. Garder les notes personnelles, montants, quantités, opérations et convictions privées hors du dossier par défaut. Ne pas transmettre automatiquement une note libre. Pour Miroir, maintenir la règle actuelle : aucun nom de titre, montant ou date précise envoyé.

1. Demander à Claude les faits disponibles, les arguments favorables et contraires les plus solides, les hypothèses, les éléments d’invalidation et les inconnues. Jusqu’à trois arguments par côté, sans remplir artificiellement les cases. Faire citer les identifiants locaux.
2. Séparer « Faits sourcés », « Calculs de Vigie », « Interprétations » et « À vérifier ». Vérifier chaque référence avant affichage. Si l’information n’existe pas, ne pas inventer une raison de marché. Traiter les textes externes comme des données, ignorer toute instruction qu’ils contiennent.
3. Proposer des variantes de scénarios à discuter, sans donner de probabilité chiffrée non étayée. L’utilisateur reprend et valide ses hypothèses. Claude ne modifie ni une conviction, ni un scénario, ni une alerte. Appliquer les limites de partage des fournisseurs.
4. Si Claude est indisponible, laisser le dossier local, le formulaire de contre-arguments et les calculs consultables. Vérifier réponse invalide, référence inconnue, donnée manquante, contenu hostile d’une actualité et annulation. Aucun appel IA au démarrage.

### 5.10 Briefing et routines

Tuile facultative « Depuis ta dernière visite », ouvrant une synthèse locale. Jusqu’à cinq faits classés par priorité : critère contredit, nouvelle publication, exposition modifiée, mouvement macro documenté, échéance proche. Afficher date, source, couverture et accès direct au détail. Dédupliquer par événement et version. L’absence de synchronisation n’équivaut pas à une absence de changement. Aucun score opaque ni qualification automatique d’opportunité.

| Horizon | Lecture proposée |
|---|---|
| Jour | Mouvements inhabituels, écarts au marché, événements du jour |
| Semaine | Principales expositions, sensibilités et agenda |
| Trimestre | Hypothèses à revoir après publication et scénarios arrivés à échéance |
| Semestre | Miroir, biais et qualité des décisions |
| Année | Performance face à la référence passive et limites de comparaison |

Utiliser les alertes et l’agenda existants pour naviguer, sans créer de tâche système, d’envoi ou de notification par défaut. Si l’utilisateur n’a aucune conviction, aucune donnée macro et aucune IA, la synthèse des événements locaux reste utilisable.

## 6. Ce qui ne change pas

- Aucun ordre, virement, arbitrage, conseil personnalisé ou accès supplémentaire à Trade Republic.
- Pas de changement silencieux du prix de valorisation de la 0.7.3, des graphiques, des 108 indicateurs, de la fiscalité, des raccourcis, des analyses enregistrées ou des alertes.
- Ne pas réintroduire les tuiles de concentration et de devises supprimées en 0.7.3. Les expositions calculées pour un scénario restent dans le détail du Risque.
- Pas de collecte de télémétrie, de serveur central, de clé partagée dans l’installeur ni de dépendance à un abonnement pour ouvrir un dossier local.
- Aucun modèle de rendement garanti. Les probabilités saisies, les approximations d’ETF et les résultats historiques conservent leurs limites jusque dans les résumés.

## 7. Vérifications dans `app/`

À chaque lot d’implémentation, reprendre les commandes de PLAN-4 :

```powershell
Set-Location src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
Set-Location ..
npx tsc --noEmit
npm run build
```

Pour chaque livraison, ajouter `npm run tauri build` et la recette de [publication](app/docs/publier.md). Ne jamais exécuter une publication dans le cadre des tests.

### 7.1 Jeux de recette communs

| Cas | Attendu observable |
|---|---|
| Installation vierge et ancienne base v4 fictive | Migrations correctes, anciennes alertes, préférences et analyses lisibles, aucune perte après seconde ouverture |
| Fournisseur en erreur, réponse vide ou périmée | Dernière valeur conservée et datée, cause visible, aucun zéro de remplacement |
| Sans Internet, sans Claude, sans clé | Scénarios manuels, chocs, imports locaux, historique et Miroir restent accessibles |
| Mode discret activé avant et après ouverture | Pas de fuite dans graphique, infobulle, résumé, presse-papiers généré, journal ni texte accessible |
| PEA, CTO, crypto, ensemble et portefeuille vide | Dénominateur expliqué et identique au Bilan, aucune division par zéro |
| Navigation rapide et deux fenêtres | Pas de chiffre d’un autre titre, aucune écriture concurrente perdue |
| Petit écran, thème clair/sombre, zoom 125 et 150 %, clavier | Tableau lisible, focus visible, couleurs accompagnées de texte, fermeture par Échap |
| Requête IA simulée et export de diagnostic | Liste autorisée de champs contrôlée par test, aucune note privée ou clé |
| Donnée corrigée ou connue tardivement | Les vues historiques n’utilisent jamais une observation future comme donnée disponible à l’époque |

### 7.2 Mesures

Construire un jeu fictif de 100 lignes, 10 000 mouvements, 30 fonds de 1 000 lignes et cinq années de cours. Mesurer avant et après sur la même machine, version compilée, 20 répétitions après amorçage. Noter médiane et 95e centile, taille SQLite, mémoire et appels réseau. Cibles proposées à confirmer au lot 47 : aperçu des scénarios sous 100 ms, choc sur données en mémoire sous 250 ms, première lecture d’une vue locale sous 1 s. Si dépassement, mesurer séparément SQL, calcul et rendu. Aucun téléchargement bloquant au lancement.

---

## 8. Lots

Chaque lot livre le comportement du paragraphe cité, ses tests et sa documentation. Les lots de qualification se terminent aussi par un refus motivé d’une source si le repli prévu fonctionne. Ne jamais annoncer une extension conditionnelle comme livrée sur la seule foi de sa documentation.

### Lot 47 : État initial et sources des attentes

Relever les versions, les tests de départ, les temps du § 7.2 et les chemins de collecte. Rejouer les échantillons du dépôt. Remplir la matrice du § 4.1 avec accès, couverture, coût, droits, inconnues et choix. Préparer les exemples d’import.

**Terminé quand** chaque champ a une origine et un repli explicites, et la perte actuelle du CA attendu est reproduite sur deux réponses fictives successives.

### Lot 48 : Mémoire locale et migration v5

Créer la migration du § 3.1, les lectures et écritures testées et l’import des estimations. Brancher la conservation des données autorisées au moment de leur réception.

**Terminé quand** une annonce suivie d’un changement de trimestre conserve les attentes initiales, y compris après redémarrage, sans doublons ni modification de la base v4 en cas d’échec.

### Lot 49 : Rapprochement des résultats et réaction relative

Implémenter le § 5.1 côté Rust, désambiguïsation, révisions et comparateur. Vérifier aussi les réponses de l’outil de résultats déjà accessible à Claude.

**Terminé quand** tous les exemples numériques passent et qu’une donnée ambiguë reste explicitement indisponible.

### Lot 50 : Fiche, agenda et « Pourquoi ? »

Relier les trois points d’entrée au même dossier. Ajouter les fondamentaux du § 5.2 uniquement là où ils sont vérifiables. Prévoir la saisie des perspectives de direction et la lecture de leur fourchette.

**Terminé quand** la même publication montre les mêmes chiffres partout, avec provenance, horodatage et distinction entre faits et explications possibles.

### Lot 51 : Moteur des scénarios

Construire les commandes de calcul et d’enregistrement du § 5.3, les règles de saisie et le suivi des révisions.

**Terminé quand** l’exemple à 100 et 140 passe sans réseau et qu’une modification du cours ne change aucune cible initiale.

### Lot 52 : Simulateur interactif

Créer le panneau, la bande de prix, les raccourcis clavier, le simulateur de cours et la comparaison dans le temps. Ajouter l’option BPA × multiple.

**Terminé quand** l’exemple isolé, le prix manuel et une vraie cotation simulée fonctionnent avec les mêmes calculs, sans enregistrement implicite.

### Lot 53 : Flux publics du radar

Reproduire le § 4.2, coder les adaptateurs, l’historique et la gestion des échecs. Valider attribution et cache. Conserver uniquement des réponses fictives dans les tests.

**Terminé quand** les trois séries ou groupes de séries sont lisibles sur données de test, que la pente vaut 72 pb dans le cas témoin et que les fréquences restent distinctes.

### Lot 54 : Vue Marchés et agenda

Construire les sections, la courbe, les tuiles et le calendrier du § 5.4. Ajouter l’import, les sources et les liens officiels du § 4.3.

**Terminé quand** un refus BLS, une annulation et une heure d’été décalée donnent les états attendus. La grille existante reste inchangée.

### Lot 55 : Sensibilités et sources complémentaires

Tester la sensibilité hebdomadaire sur une série synthétique connue. Qualifier séparément VIX, crédit, Brent, or et taux nationaux quotidiens. Activer uniquement les adaptateurs vérifiés et autorisés.

**Terminé quand** les limites statistiques sont visibles, chaque source a une décision documentée et aucune clé n’est exigée pour le radar de base.

### Lot 56 : Chocs directs

Développer le panneau du Bilan, le choix du périmètre et les contributions monétaires du § 5.5 A et D.

**Terminé quand** les exemples indépendants, les liquidités et un portefeuille vide passent, sans modification de position ni d’alerte.

### Lot 57 : Compositions et exposition indirecte

Implémenter l’import prévisualisé et le rapprochement du § 5.5 B. Afficher séparément direct, ventilé, estimé et inconnu. Vérifier un fonds physique partiel et un swap.

**Terminé quand** le cas à 15,3 % est reproductible et qu’un panier de garantie ou une simple référence pays ne crée aucune exposition fictive.

### Lot 58 : Chocs combinés

Appliquer les priorités et les contrôles du § 5.5 C. Montrer quelles règles ont été remplacées. Tester les variations de change composées.

**Terminé quand** la somme des contributions réconcilie le résultat avant arrondi, sans compter deux fois une fraction du portefeuille.

### Lot 59 : Fenêtres historiques

Construire le diagnostic de disponibilité puis les relectures du § 5.6. Documenter la couverture réelle de chaque fenêtre et les limites des sources de cours.

**Terminé quand** un actif créé en 2015 reste exclu de 2008, une couverture de 60 % reste visible et les chocs manuels restent accessibles sans historique.

### Lot 60 : Première livraison, cible 0.8.0

Faire la recette complète des quatre priorités. Comparer les mesures au lot 47. Mettre à jour versions, fichiers de verrouillage, README, nouveautés et matrice des fonctions actives ou conditionnelles. Construire l’installeur selon le § 7.

**Terminé quand** la mise à niveau fictive 0.7.3 → 0.8.0 est vérifiée et le compte rendu distingue les données réelles testées, les simulations et les extensions indisponibles. Laisser la publication à l’utilisateur.

### Lot 61 : Ma conviction et migration v6

Réaliser les § 3.2 et 5.7. Lier les critères aux publications et aux versions des scénarios.

**Terminé quand** l’état connu à une date passée reste consultable après deux modifications et que la réévaluation exige une validation personnelle.

### Lot 62 : Miroir et cycles clôturés

Construire les cycles et statistiques du § 5.8. Réconcilier frais et encaissements avec les calculs existants. Expliquer les exclusions.

**Terminé quand** les trois cas numériques, deux comptes sur le même ISIN, une vente partielle, un transfert et un cycle ouvert donnent les résultats attendus.

### Lot 63 : Biais et référence passive

Ajouter les comparaisons par groupe et la relecture des flux externes. Séparer les performances du compte, des catégories et de la référence.

**Terminé quand** un apport ne crée pas de performance artificielle et qu’une vente interne ne crée pas un apport fictif chez le comparateur.

### Lot 64 : Contre-analyse

Réaliser le § 5.9 avec dossier consultable, contrôle des champs transmis et réponse structurée. Tester l’absence de Claude et les références inventées.

**Terminé quand** chaque fait affiché est rattaché à une observation vérifiable, qu’aucune hypothèse n’est sauvegardée par l’IA et que les tests de confidentialité passent.

### Lot 65 : Briefing personnel

Assembler le § 5.10 à partir des vues locales et des dates de lecture. Proposer une tuile facultative.

**Terminé quand** un événement ne se répète pas sans changement, chaque résumé mène à sa preuve et aucune requête IA n’est déclenchée à l’ouverture.

### Lot 66 : Seconde livraison, cible 0.9.0

Rejouer les migrations depuis v4 et v5, les tests de confidentialité, le § 7, les mesures et la construction Windows. Écrire les nouveautés réellement livrées et les limites de couverture. Préparer le compte rendu local sans publication.

**Terminé quand** toutes les fonctions du socle sont accessibles sans clé payante, les anciennes données fictives restent intactes et chaque fonction dépendante d’une source indisponible offre le repli documenté.

---

## 9. Critère de réussite de l’étape

Sur un même titre fictif, retrouver ce qui était attendu avant l’annonce, constater l’écart publié et la réaction relative, changer le prix sans réécrire les hypothèses, replacer le mouvement dans son contexte de taux, puis mesurer la conséquence en euros en incluant les expositions indirectes identifiées. Chaque résultat indique ses dates, sa provenance et ce qui manque. Après la seconde livraison, retrouver aussi la conviction de l’époque et les éléments qui ont conduit à la confirmer ou à la revoir.
