# Étude, étape 19 : les comptes bancaires de BoursoBank

Étude du 1er janvier 2027, **validée le même jour**, puis réduite à **trois pages** : Comptes, Dépenses, Épargne. Aucun code dans Vigie. Point de départ : `main`, Vigie 0.14.8, SQLite v16. Maquette : [maquettes/boursobank-banque.html](maquettes/boursobank-banque.html). La connexion est celle de [PLAN-18](PLAN-18.md) (§ 3 et 4), dont la partie bourse reste en pause. Les lots jusqu'à 175 sont pris : ceux-ci commencent au 176.

**La page « À venir » est abandonnée** à la demande de l'utilisateur, le 1er janvier 2027, après le second essai : ni prévision, ni échéance, ni liste d'abonnements. La détection s'y trompait trop. Ne pas la reproposer.

## Verdict

**Faisable.** Deux essais ont lu le solde, toutes les opérations sans ligne illisible, et leur catégorie. Les trois pages reposent sur des données déjà vues.

## 1. Ce que l'essai a montré

| Point | Résultat |
|---|---|
| Connexion | réussie à chaque essai, sans téléphone |
| Opérations | toutes lisibles, sur plusieurs mois |
| Plus ancien | début du compte ou limite du site, à confirmer |
| Catégories | lue sur toutes les opérations |
| Opérations en attente | reconnues ; l'égalité avec le solde n'a pas pu être contrôlée |
| Virements vers les courtiers | retrouvés des deux côtés, sans doute restant avec la règle corrigée (§ 3) |
| Durée de la session | plus de 5 minutes ; au-delà, pas mesurée |

## 2. Les trois pages

| Page | Question | Calcul |
|---|---|---|
| **Comptes** | combien j'ai, qu'est-ce qui vient de passer ? | solde lu ; courbe refaite en remontant les opérations depuis ce solde |
| **Dépenses** | est-ce plus que d'habitude ? | sorties du mois, sans l'épargne ni les virements entre ses comptes, contre la moyenne des trois mois d'avant **au même jour** |
| **Épargne** | combien je mets de côté, où, et d'où ? | virements vers livrets et courtiers, moins ce qui en revient ; **les versements venus d'une autre banque comptent aussi**, sur leur ligne |

Avec un seul compte, il n'y a pas de colonne « Mes comptes ». Sans livret, Épargne ne montre que la bourse. Avec moins de trois mois d'opérations, pas de comparaison, plutôt qu'une moyenne fausse.

## 3. Reconnaître

### Ce qui est de l'épargne (Épargne)

Dans l'ordre, du plus sûr au moins sûr :

1. **Le même argent des deux côtés** : une sortie de la banque et un dépôt du même montant chez un courtier, à cinq jours près, c'est le même virement ; le plus proche d'abord. Sont écartés avant de comparer :
   - **l'argent qui va d'un compte de courtier à un autre** : même montant, dix minutes au plus (`TRANSFER_OUT` et `TRANSFER_IN` de Trade Republic vers son PEA, XTB vers Trade Republic, un compte IG vers l'autre) ;
   - **l'argent d'une autre banque**, compté à part (voir plus bas) : Trade Republic donne l'IBAN d'origine de chaque dépôt (`counterparty_iban`, déjà dans `raw`). Le code banque 40618 est BoursoBank.

   Deux dépôts du même montant **chez le même courtier** sont deux virements, sans doute possible. Vigie ne demande que si deux courtiers **différents** conviennent ; rien n'est compté avant la réponse.
2. **Un livret** du même client BoursoBank.
3. **Un bénéficiaire désigné une fois** par l'utilisateur : les suivants sont reconnus.

Un nom de courtier dans un libellé ne suffit pas : il est proposé, pas compté.

**Règle vérifiée le 1er janvier 2027** sur de vraies opérations : aucun virement à confirmer. Les mouvements restés sans pareil s'expliquent par un passage entre courtiers, une autre banque ou un transfert de titres.

**Depuis une autre banque** (choix de l'utilisateur, 1er janvier 2027). Un dépôt chez un courtier qui n'est ni interne, ni retrouvé sur le compte BoursoBank, compte sur la ligne « Depuis une autre banque » : Vigie le connaît par le courtier, sans connexion à l'autre banque. De même, un retrait parti ailleurs s'en déduit.

- Un dépôt d'IBAN BoursoBank sans pareil sur le compte est **à confirmer**, pas compté : un transfert de PEA n'est pas de l'argent mis de côté.
- La page commence à la première opération bancaire connue : avant, rien ne dit d'où vient l'argent.
- Pas de « part de ce que tu as reçu » : les revenus arrivés dans l'autre banque sont inconnus, le pourcentage serait faux.

### Les catégories (Dépenses)

Celle de BoursoBank d'abord ; celle que l'utilisateur a choisie pour ce marchand la remplace. Sans l'une ni l'autre : « À classer ». Rien n'est deviné. Un changement dans Vigie ne modifie rien chez BoursoBank.

## 4. Décisions

- **D1 — Une famille « Banque »** à côté de Comptant, Levier et Assurance vie. Le courtier est déclaré au catalogue, les pages ne le nomment pas. Si la partie bourse reprend un jour, elle s'ajoute à la même connexion.
- **D2 — Jamais additionné.** Le solde bancaire n'entre ni dans la valeur des placements, ni dans les gains, ni dans la fiscalité.
- **D3 — Jamais envoyé.** Aucune opération bancaire ne part vers l'assistant, le briefing ou les rapports. Un test le vérifie. Les journaux ne contiennent ni libellé, ni montant.
- **D4 — Lecture seule.** Liste fermée d'adresses, reprise de l'outil d'essai et vérifiée par un test comme pour Trade Republic. Ni virement, ni RIB, ni page de carte.
- **D5 — Mot de passe non gardé** (PLAN-18 D2). Session et numéro client au coffre. Si la session dure moins d'une heure, l'utilisateur choisira entre retaper le mot de passe et le garder au coffre ; rien ne change sans lui.
- **D6 — Quand lire.** À l'ouverture de Vigie et sur « Actualiser », si la session tient. Pas de lecture répétée en fond. Jamais de mot de passe envoyé deux fois.
- **D7 — Tout ou rien.** Une ligne illisible, une page manquante : la dernière lecture complète reste, avec sa date. L'égalité « ancien solde + nouvelles opérations = nouveau solde » est contrôlée, une fois vérifié au lot 179 qu'elle tient avec les opérations en attente.
- **D8 — Opérations en attente** : affichées comme telles, remplacées à chaque lecture, hors des moyennes, pour ne pas compter deux fois.
- **D9 — L'historique s'accumule.** Chaque lecture reprend les 45 derniers jours ; ce qui est gardé reste, même si BoursoBank ne le montre plus.
- **D10 — Choix des comptes** après la connexion. Un compte décoché n'est jamais ouvert. « Oublier ce compte » efface ses opérations, ses choix et la session.
- **D11 — Ce qui est gardé** : date, libellé, montant, catégorie, identifiant de l'opération. Ni nom, ni IBAN, ni page du site. La base n'est pas chiffrée, comme aujourd'hui pour les courtiers : ces données sont plus parlantes, l'utilisateur doit le savoir.

**Migration** : des tables neuves seulement (comptes, soldes, opérations, catégories choisies, bénéficiaires), sans toucher aux existantes. Le numéro est pris à la livraison. Une base passée au nouveau format ne s'ouvre plus avec une version plus ancienne : tout essai se fait sur une copie (`VIGIE_DATA_DIR`).

## 5. Les lots

| Lot | Contenu | Vérifié quand | Arrêt et retour vers l'utilisateur |
|---|---|---|---|
| 176 | **Second essai**, hors de Vigie : catégories, opérations en attente, virements vers les courtiers. **Fait le 01/01/2027.** Restent `docs/boursobank.md` et les échantillons inventés | — | |
| 177 | Maquette corrigée : trois pages, un seul compte, virements à confirmer | validée par l'utilisateur | validée le 1er janvier 2027 |
| 178 | Connexion, attente du téléphone, coffre, liste fermée, choix des comptes | clavier inconnu, mot de passe refusé, téléphone non confirmé, session finie, avis à lire | fait le 1er janvier 2027 (`src/bourso/`, essai des écrans : `scripts/etape19.html`) ; connexion réussie sur le vrai compte le même jour ; durée de session à relever |
| 179 | Famille Banque, migration, lecture, D7 à D9 | photographies des autres courtiers identiques ; base venant de 0.14.8 ; lecture coupée au milieu ; égalité des soldes et durée de session relevées | codé le 1er janvier 2027 (format 17, `src/db/bank.rs`), testé sur un faux site, puis accepté par l'utilisateur sur son vrai compte. Restent à relever sur le vrai compte : égalité des soldes (notée oui ou non au journal technique à chaque lecture, sans montant) et durée de session |
| 180 | Page **Comptes** | la courbe finit sur le solde lu | fait le 1er janvier 2027. Le mois dit « Reçu » et « Dépensé » depuis le lot 181 ; « Mis de côté » attend le lot 182 |
| 181 | Page **Dépenses** et catégories. **Publiable** | un total refait à la main sur un mois réel | codé le 1er janvier 2027 (format 18, `src/domain/banque.rs`), total refait à la main sur des données inventées ; total d'un mois réel jugé juste par l'utilisateur le même jour. Un choix de catégorie vaut pour tout le marchand (libellé sans ses chiffres) et passe avant tout le reste |
| 182 | Page **Épargne**, rapprochement avec les courtiers | un virement réel vers un courtier retrouvé des deux côtés ; un versement d'une autre banque compté une seule fois ; un passage XTB vers Trade Republic jamais compté | |
| 183 | Livraison : photographie, `connecteurs.md`, `NOUVEAUTES.md` | | |

Le lot 181 peut sortir seul.

## 6. Les réserves

- **Accès non officiel** : BoursoBank peut le couper, changer son site, ou juger que saisir ses codes dans Vigie manque à ses conditions (PLAN-18 § 4).
- **Historique court** : rien avant la plus ancienne opération que le site rend.
- **Essais sur un seul vrai compte** : compte joint, débit différé et livrets ne seront pas vérifiés. Un format inconnu est refusé, pas deviné.

## 7. Ce qu'il faut de l'utilisateur

1. ~~Valider la maquette corrigée (lot 177).~~ Fait le 1er janvier 2027.
2. ~~Refaire le total d'un mois réel (lot 181).~~ Fait le 1er janvier 2027.
