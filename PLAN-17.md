# Plan d'exécution, étape 17 : calculateur de marge et alertes d'IG

Plan du 29 décembre 2026, revu le 30 : la page Marge devient un calculateur de risque. **Fait : lots 161 à 164** (les trois vues et la recherche d'un marché), pas publiés. Restent 160 (avec des positions ouvertes) et 165 à 168. Point de départ : `main`, Vigie 0.14.7, SQLite v14. Maquette : `maquettes/ig-alertes.html` (chiffres inventés).

## 0. Le but

- **Savoir si l'on a pris trop de risque** : la page Marge compare le compte aux limites que la personne s'est fixées, et dit de combien les marchés peuvent aller contre elle avant que le courtier ferme.
- **Prévoir** : la chance d'atteindre le seuil dans le mois, et l'effet d'un jour de crise.
- **Essayer avant d'agir** : changer la taille de ses positions, en ajouter une, voir le compte réagir.
- **Préparer sa défense au calme**, et se la voir rappeler au bon moment.
- **Prévenir** quand un cours approche d'un stop, quand la marge monte, quand la perte du jour dépasse un montant, ou quand un marché atteint un niveau.

Vigie ne passe toujours aucun ordre. Les règles du § 0 de PLAN-12 restent valables : rien ne s'additionne entre courtiers, aucun nom de courtier écrit dans les écrans, dépôt public sans vraie donnée.

## 1. Ce que l'étude du code a montré

| Constat | Où | Conséquence |
|---|---|---|
| Les cours et les chiffres des comptes sont relus chaque minute | `refresh_prices`, `sync/leverage.rs` | Les alertes de marge et de perte du jour ne demandent aucun appel de plus |
| Les **positions et leurs stops** ne sont relus que toutes les 30 min, ou quand les fonds ou la marge changent | même fichier | Un stop déplacé chez IG peut rester ignoré 30 min : D3 |
| Si les fonds ou la marge changent moins de 5 min après une lecture complète, rien n'est mis à jour en attendant | `full_read_gap` | Vigie serait aveugle au moment où l'on trade : D3 |
| Sans position connue, aucune relecture à la minute | `Refresh::Nothing` | Une première position peut être vue 30 min trop tard : D3 |
| Une alerte est liée à un ISIN et son type est limité par la table | `alerts`, `migrate_v4.sql` | Tables à part pour IG, donc une migration (§ 3) |
| Le gain calculé par Vigie est comparé à celui d'IG | `gains_agree` | S'il ne retombe pas dessus, aucune simulation n'est affichée : D15 |
| Les cours sont demandés par `GET /markets` avec `SNAPSHOT_ONLY` | `ig/mod.rs` | D'après la documentation d'IG, le même appel sans ce filtre rend le **taux de marge** du marché et sa taille minimale : D13. À vérifier sur un vrai compte |
| IG écrit qu'il commence à fermer les positions quand le capital tombe à **50 % de la marge**, sans le garantir | [page d'IG](https://www.ig.com/fr/gestion-risques) | Le seuil peut être montré : D11 remplace la fin de D14 de PLAN-12 |
| Positions dans une autre devise que le compte : aucune somme | `totals`, `domain/leverage.rs` | Une seule position en dollars éteindrait tout le calculateur : D14 |

### Ce que font les professionnels

Recherche du 30 décembre 2026, d'après les pages publiques de chacun. Ce sont leurs mots, pas un essai de leurs outils.

| Chez eux | Source | Repris dans Vigie |
|---|---|---|
| **OpenGamma** : effet d'un ordre sur la marge avant de le passer | [documentation](https://docs.opengamma.com/) | « Avant d'ouvrir une position » : D9 |
| **OpenGamma** : quelle position crée la marge ; elle ne s'additionne pas simplement | [négoce de matières premières](https://opengamma.com/discipline-controlling-capital-allocation-in-commodity-trading/) | « Part du risque » : D18 |
| **OpenGamma** : un coussin ni trop petit ni trop grand, réglé sur les mouvements passés | [guide](https://opengamma.com/wp-content/uploads/2021/03/A-HOW-TO-GUIDE-Margin-Best-Practices-CTFs.pdf) | Coussin comparé à la pire journée : D17 |
| **CME, SPAN 2** : marge tirée des journées passées rejouées et de scénarios de crise | [cadre](https://www.cmegroup.com/clearing/files/cme-span-2-margin-framework.pdf) | Positions rejouées sur un an : D17 |
| **Interactive Brokers** : coussin avant liquidation, signalé avant d'être épuisé | [coussin](https://www.interactivebrokers.com/support/faq/content/34494478) | Coussin en tête de page, alertes par paliers : D20 |
| **Interactive Brokers** : la marge exigée peut être relevée sans préavis | [exigences de marge](https://ibkb.interactivebrokers.com/article/2188) | Case « Marges relevées de moitié » : D8 |
| **Saxo** : alertes à 75 et 90 % d'utilisation, fermeture à 100 % | [75 %](https://www.home.saxo/en-hk/accounts/margin-lending/faqs), [90 %](https://saxopartnerconnect.zendesk.com/hc/en-us/articles/32081323376157-Understanding-margin-utilisation-and-margin-calls-at-Saxo) | Paliers : D20 |

Écarté : choisir une autre chambre de compensation ou répartir ses positions entre courtiers pour payer moins de marge (sans objet pour un particulier chez IG), et l'ordre de liquidation d'Interactive Brokers (rien de tel trouvé chez IG, et ce serait une écriture).

## 2. Décisions

### Les alertes

- **D1 — Quatre alertes.** Les trois premières se règlent sous la cloche, la dernière sur la page Positions, là où se règlent déjà les alertes d'un titre.

| Alerte | Se déclenche | Peut se redéclencher |
|---|---|---|
| Un cours est à moins de X % de mon stop | pour chaque position : écart entre cours de clôture et stop, divisé par le cours | quand l'écart repasse au-dessus de 1,5 fois X, ou si le stop est déplacé |
| Ma marge dépasse X % de mon capital | marge ÷ capital, compte par compte | quand elle redescend 5 points sous X ; paliers de D20 |
| Ma perte du jour dépasse X € | gain du jour du courtier, celui de son onglet | le lendemain |
| Un marché passe au-dessus ou en dessous d'un niveau | cours du milieu, celui du graphique | non : une seule fois |

- **D2 — Éteintes au départ**, avec 0,5 % et 50 % proposés. Ce sont des exemples à régler, pas des conseils. Aucun montant n'est proposé pour la perte du jour.
- **D3 — Relire les positions plus souvent.** Une lecture légère, sans l'historique, toutes les 5 min, et dès que les fonds ou la marge changent, au plus une fois par minute. Elle coûte 2 appels par compte environ : le plafond de Vigie (10 par minute) ne change pas. Un stop déplacé est donc vu en 5 min au plus en régime normal.
- **D4 — Ne juger que du sûr.** Seulement après une lecture réussie, jamais sur un marché fermé ou sans cours. La perte du jour attend que l'historique explique un changement des fonds, sinon un retrait passerait pour une perte. Elle n'est pas jugée pour un compte qui n'est pas en euros.
- **D5 — Un niveau survit à la position.** Son marché reste dans l'appel des cours, même sans position ouverte.
- **D6 — Notification.** Le même canal que les alertes actuelles, une ligne dans « Dernières alertes ». En mode discret, le texte des alertes de stop, de marge et de perte est caché.

Limite écrite sous la cloche : **les alertes ne marchent que si Vigie est ouverte**, y compris réduite près de l'horloge, et une fois par minute. Un mouvement brusque peut toucher le stop avant l'alerte. Elles ne remplacent pas un stop.

### Le calculateur (page Marge)

**Trois vues**, pour que la page reste légère : **Maintenant** (D7, D10, D24, D26), **Prévoir** (D8, D17, D22, D25) et **Atelier** (D9, D23). Elles remplacent le tableau à 1, 2 et 5 % et les barres d'exposition.

- **D7 — « Ton risque maintenant ».** Une phrase, puis le coussin (D17), le capital, la marge, disponible et exposition, puis quatre limites avec leur état :

| Limite | Calcul | Exemple de la maquette |
|---|---|---|
| Marge utilisée | marge ÷ capital | au plus 50 % |
| Perte si tous les stops sont touchés | somme des pertes aux stops ÷ capital | au plus 10 % |
| Perte au stop de la position la plus risquée | la plus grande perte ÷ capital | au plus 3 % |
| Mouvement contre toi avant le seuil de clôture | D11, sans compter les stops | au moins 10 % |

  Le verdict vient **des limites de la personne**, jamais d'un avis de Vigie. Au départ elles sont vides et la page invite à les remplir ; les valeurs ci-dessus sont des exemples, pas des conseils. La limite de marge est la même que celle de l'alerte sous la cloche. Une position sans stop met les deux limites de perte « À vérifier », jamais « Respectée ».

- **D8 — « Et si les marchés vont contre toi ? »** Un curseur, une courbe du capital face à la marge, et deux zones : plus de marge disponible, puis seuil de clôture. Tous les marchés ou un seul, avec ou sans les stops. Une case relève toutes les marges de moitié, pour voir l'effet d'un courtier qui les augmente. Avec les stops, une position dont le stop est atteint perd ce montant et libère sa marge.
- **D9 — Une position de plus, dans l'atelier.** Marché, sens, taille, stop. La page donne la **plus grande taille** qui n'en dépasse aucune, arrondie vers le bas et jamais sous la taille minimale du marché. Aucun bouton n'envoie d'ordre.
- **D10 — « D'où vient le risque ».** Chaque position avec sa part du risque, sa marge, son stop, sa perte au stop et son **cours de rupture** : le niveau où le courtier commencerait à fermer si ce marché bougeait seul, sans le stop. Sous le stop, sa distance en **jours ordinaires** (distance ÷ écart type d'une séance) : un stop à 0,3 jour peut être touché sans vrai retournement. Le cours de rupture est aussi une ligne du graphique de la page Positions, à la demande.

- **D11 — Le seuil de clôture.** Capital ≤ 50 % de la marge. La règle est **déclarée par le courtier** dans son catalogue, pas écrite dans l'écran. Un courtier qui n'en déclare pas n'a pas ce seuil. Le texte dit « commencerait à fermer », car IG ne garantit ni le moment ni le cours. Le compte de la personne est particulier et n'est pas à risque limité (réponse du 30 décembre) : c'est le cas que décrit la page d'IG.
- **D12 — Les formules.** Perte au stop : achat (cours − stop) × taille × contrat, vente l'inverse, **par rapport à maintenant**. Calcul prudent : tous les marchés vont contre chaque position en même temps, la marge d'une vente monte avec le cours, celle d'un achat n'est pas réduite, et deux positions de sens contraire sur un même marché ne se compensent pas.
- **D13 — La marge de chaque position.** Exposition × taux du marché, relu une fois par jour. Le total affiché reste **celui d'IG**. Il est réparti entre les positions selon le taux de chacune, tranches comprises. Si la somme calculée s'en écarte de plus de 5 % (stop garanti…), la marge par position est annoncée « ≈ ».
- **D14 — Autres devises.** Le lot 161 regarde si IG donne un taux de change fiable avec le marché. S'il n'y en a pas, la page montre les chiffres d'IG et dit pourquoi elle ne simule pas.
- **D15 — Quand Vigie ne sait pas.** Un cours manquant, un stop déjà dépassé ou un gain différent de celui d'IG : pas de simulation, et la raison. Un calcul faux serait pire que rien.
- **D16 — Chercher un marché.** Pour essayer un marché jamais ouvert, il faut un nouvel appel en lecture, `GET /markets?searchTerm=…`, seulement quand la personne cherche. **Autorisé par l'utilisateur le 30 décembre 2026**, en lecture seule ; écrit dans la liste de `docs/connecteurs.md`.

- **D17 — Un an rejoué, et le coussin.** Les variations des 250 dernières séances de chaque marché sont appliquées ensemble aux positions d'aujourd'hui. Les marchés qui bougent ensemble, ou en sens contraire, sont donc comptés comme ils ont vraiment bougé. La page montre la **mauvaise journée** (moyenne des 5 % de séances les plus mauvaises) et la **pire**. Le **coussin** est ce qui peut être perdu avant le seuil de clôture (capital − 50 % de la marge), en euros et en nombre de pires journées. Les stops ne sont pas comptés, et la page dit qu'une journée pire reste possible.
- **D18 — Part du risque.** Ce que chaque position pèse dans les mauvaises journées ; les parts font 100 %. Un nombre négatif : la position amortit les autres.
- **D19 — Revenir dans ses limites.** Quand une limite est dépassée, la page calcule ce qui suffirait : réduire tout de X %, ou fermer telle position. C'est du calcul sur les limites de la personne, pas un conseil. Ajouter de l'argent n'est pas proposé : cela augmente ce qui peut être perdu.
- **D20 — Alerte de marge par paliers.** À la limite de la personne, puis à 75, 90 et 100 % du capital. À 100 %, plus rien n'est disponible ; chez IG la fermeture vient après, donc il reste du temps pour agir. Chaque palier prévient une fois.
- **D21 — L'historique.** 250 bougies d'un jour par marché avec `GET /prices/{epic}`, déjà autorisé, puis une par jour. Il compte dans le quota d'historique d'IG, 10 000 points par semaine (relevé le 30 décembre). Les séances sont alignées par date ; une séance qui manque à un marché est écartée pour tous. Sous 100 séances communes, le bloc dit pourquoi il est vide et le reste de la page marche.

- **D22 — Le mois qui vient.** 1 000 mois de 20 séances, fabriqués en tirant au hasard des blocs de 5 séances consécutives dans l'année passée, les mêmes dates pour tous les marchés. La **tendance passée est retirée** : une bonne année ne doit pas promettre une bonne suite. La page donne la chance d'atteindre le seuil de clôture, celle de ne plus rien avoir de disponible, et un mauvais mois (1 sur 20 fait pire). Les stops ne sont pas comptés. Jamais « 0 » : au mieux « moins de 1 sur 100 ». Le tirage est fixe pour les mêmes positions, sinon le chiffre bougerait tout seul. Le texte dit que c'est une estimation tirée d'une seule année.
- **D23 — L'atelier.** Une réglette par position, de fermée à deux fois la taille, et la position de D9. À droite, le compte maintenant et l'essai, ligne par ligne, en direct. **« Alléger au plus juste »** cherche, par pas de 5 %, la position qui rapproche le plus des limites pour chaque euro d'exposition retiré. C'est une bonne solution, pas forcément la meilleure, et le bouton ne dit pas laquelle garder. L'essai peut être passé dans la vue Prévoir. Il n'est pas enregistré et rien n'est envoyé.
- **D24 — Mon plan de défense.** Pour chaque palier de D20, la perte qui y mène et une phrase écrite par la personne (« couper la moitié de… »). L'alerte du palier la rappelle. Vigie ne l'exécute jamais. C'est la version personnelle du plan d'urgence que le [Conseil de stabilité financière](https://www.fsb.org/2024/12/liquidity-preparedness-for-margin-and-collateral-calls-final-report/) recommande aux professionnels.
- **D25 — Les jours de crise.** Quatre scénarios par type de marché, avec le signe du marché : une vente gagne quand il baisse. **Sauf pour une devise**, toujours comptée contre la position : le sens d'une paire est une convention. La personne peut modifier chaque mouvement (`lev_crises`). Le marché saute, donc les stops ne sont pas comptés. Repères réels : CAC 40 à [−12,28 % le 12 mars 2020](https://www.tradingsat.com/cac-40-FR0003500008/actualites/cac-40-en-plein-krach-boursier-le-cac-40-boucle-la-pire-seance-de-son-histoire-904265.html), pétrole [jusqu'à −25 % en séance le 9 mars 2020](https://www.boursorama.com/bourse/actualites/une-semaine-en-bourse-le-recap-du-9-au-13-mars-2115c03118181e0e5aab9dfaef9aa0ae), franc suisse [environ +15 % sur la journée du 15 janvier 2015](https://www.everycrsreport.com/files/20150211_IN10230_fbd6178a37df59924423af5f8ec3545533730cb8.html). **Les autres nombres de la maquette sont des hypothèses** : chacun est à sourcer au lot 162 ter, ou à présenter comme une hypothèse modifiable.
- **D26 — Le même pari, et l'histoire du coussin.** Deux positions qui gagnent et perdent les mêmes jours (corrélation d'au moins 0,6, sens compris) sont signalées. La courbe du coussin sur un mois vient des relevés déjà gardés dans `lev_balances` : aucun appel de plus.

## 3. Base de données

Une migration **additive** : v15 pour les trois premières tables, v16 pour les crises modifiées et ce qu'il faut pour essayer un marché non détenu (faites) ; celles des alertes viendront avec leur lot, dans une autre. Les alertes existantes ne sont pas touchées. Une Vigie plus ancienne ne pourra plus ouvrir la base : `NOUVEAUTES.md` le dira, et les essais se font sur une copie.

| Table | Contenu |
|---|---|
| `lev_limits` | compte, limite, valeur |
| `lev_defence` | compte, palier, phrase de la personne |
| `lev_market_rules` | marché, taux de marge, taille minimale, date de lecture |
| `lev_alerts` | connexion, marché (niveau seulement), type, seuil, active ou non |
| `lev_alert_states` | alerte, cible (position, compte ou connexion), armée ou non, dernier déclenchement, stop jugé |
| `lev_alert_log` | alerte, date, titre, message, marché |

## 4. Les lots

Les lots 153 à 159 sont réservés à PLAN-16.

| Lot | Contenu | Arrêt si |
|---|---|---|
| 160 | **Contrôle par l'utilisateur** sur son vrai compte (§ 6), avec la commande du lot 161 | les gains, la marge ou les stops ne correspondent pas à IG |
| 161 | Lecture du taux de marge, de la taille minimale et du change ; comparaison avec la marge et les gains d'IG ; quota d'historique relevé (D21). **Écrit et testé sur le faux serveur** (`ig/controle.rs`) ; **taux, taille minimale, recherche et quota confirmés sur le vrai compte** le 30 décembre, qui n'avait aucune position : marge, gains et change restent à comparer | IG ne rend pas le taux |
| 162 | Le calcul pur et testé : limites, seuil, mouvement, stops, position de plus ou de moins, plus grande taille, retour dans les limites | — |
| 162 bis | Un an rejoué, coussin, part du risque (D17, D18, D21). Bougies gardées dans la table du graphique | le quota d'historique ne suffit pas |
| 162 ter | **Fait** (`domain/trial.rs`). Mois simulés, crises, cours de rupture, même pari, allègement (D22, D23, D25, D26) | — |
| 163 | Migration, limites et plan enregistrés, vue **Maintenant**. **Publiable seule** | — |
| 163 bis | **Fait.** Vues **Prévoir** et **Atelier** | — |
| 164 | **Fait, jamais essayé sur le vrai IG.** Recherche d'un marché (D16) dans l'atelier ; l'appel existe depuis le lot 161 | — |
| 165 | Lecture légère des positions (D3) | le quota d'IG est atteint |
| 166 | Moteur des quatre alertes, branché après chaque lecture réussie | — |
| 167 | Cloche, niveaux sur la page Positions, ligne sur le graphique, notifications | — |
| 168 | Documents, mesures, recette, livraison | — |

## 5. Vérifications

- À chaque lot : `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, photographies des autres courtiers identiques.
- **Calcul** : achat, vente, taille de contrat, avec et sans stop, seuil jamais atteint, capital négatif, compte vide. Un an rejoué : parts dont la somme fait 100 %, achat et vente du même marché qui s'annulent, séance manquante, historique trop court. Mois simulés : tirage reproductible, comparé à un cas calculable à la main, moins de 200 ms pour 10 positions. Cours de rupture revérifié en y plaçant le marché. L'allègement laisse toujours le compte dans ses limites, ou dit qu'il n'y arrive pas. Chaque action de D19 est revérifiée : après elle, plus aucune limite n'est dépassée. La plus grande taille est refusée dès le pas suivant. Le calcul vit dans le cœur en Rust ; le curseur reste fluide.
- **Alertes** : une seule notification tant que le cours reste près du stop ; stop déplacé ; position fermée ; deux comptes ; redémarrage de Vigie ; marché fermé ; retrait d'argent ; passage de minuit.
- **Quota** : appels comptés sur le faux serveur avec un et deux comptes, session v2 et v3.
- **Lecture seule** : aucun ordre possible ; `ig/read_only.rs` n'accepte que la recherche de D16 en plus.
- **Migration** : v14 vers v16 sans perte, échec en route sans effet.
- **Écran** : la maquette à 1600, 1280 et 800 px, dans les deux thèmes et en mode discret.

## 6. Ce qu'il faut de l'utilisateur

1. **Fait le 30 décembre 2026** : compte particulier, pas à risque limité, recherche de marché autorisée.
2. Lots 160 et 161 : lancer la commande de contrôle (`app/docs/ig.md`), de préférence avec au moins un achat et une vente ouverts, et coller son résultat. Il ne contient ni montant ni identifiant. Il dit aussi si des positions sont dans une autre devise que l'euro (D14).
3. Comparer à l'œil un stop et la marge totale de la page Positions avec l'écran d'IG.
4. Dire si une **option à barrière** ouverte apparaît dans la page Positions. Sa perte est limitée autrement que par un stop : l'afficher « Sans stop » serait faux. Tant que ce n'est pas vu, c'est une inconnue.
