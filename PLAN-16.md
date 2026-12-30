# Étude, étape 16 : Bourse Direct

Étude du 29 décembre 2026, **à valider**. Aucun code. Point de départ : `main`, Vigie 0.14.6, SQLite v14. Demande de l'utilisateur : de préférence **sans fichier**, par une API ou autrement.

## Verdict

Bourse Direct n'a **pas d'API publique**. Une connexion directe est faisable par l'espace client, comme pour Trade Republic : comptes, espèces, positions avec ISIN et cours arrivent dans un flux structuré. L'historique est plus fragile.

Une réserve : les [mentions légales](https://www.boursedirect.fr/fr/infos/mentions-legales) interdisent « tout moyen de récupération automatique pour collecter les données diffusées sur le site ». Elles ne disent pas si cela vise un client qui lit son propre compte. La décision revient à l'utilisateur.

## 1. Les accès possibles

| Accès | Sans fichier | Ce qu'il donne | Verdict |
|---|---|---|---|
| API officielle | — | aucune trouvée ; plusieurs projets disent qu'il n'y en a pas | impossible |
| **Espace client, connexion dans une fenêtre de Vigie** | oui | comptes, espèces, positions, cours ; historique par une autre page | **recommandé** |
| Espace client, identifiants gardés par Vigie | oui | la même chose | écarté : mot de passe à garder, et 3 échecs bloquent le compte |
| Agrégateur (Powens) | oui | positions et espèces ; historique sans les titres | possible mais fragile (§ 6) |
| Accès de consultation pour un tiers | à demander | prévu par un formulaire de Bourse Direct ; forme inconnue | **à demander** (§ 6) |
| Finary comme relais | oui | ce que Finary a reçu de Powens | écarté : API non publique, connexions automatiques bloquées |
| ProRealTime | — | passage d'ordres ; pas d'accès extérieur trouvé | sans intérêt ici |
| Avis d'opéré PDF | non | chaque opération : ISIN, quantité, cours, frais, taxes | **secours**, le plus précis |
| Export Excel du portefeuille | non | les positions d'un jour | inutile si la connexion marche |

## 2. Ce qu'on sait, et d'où

Rien n'a été essayé sur un vrai compte. Sources : code public de [Picsou](https://github.com/Picsou-Finance/picsou-finance), de [woob](https://github.com/rbignon/woob), de [Portfolio Performance](https://github.com/portfolio-performance/portfolio) et de [beancount-bd](https://github.com/ArthurFDLR/beancount-bd).

- **Connexion** : identifiant, mot de passe, puis un code par SMS ou application. D'après la FAQ, il est redemandé tous les 30 jours et sur un nouvel appareil.
- **Portefeuille** : un flux Socket.IO (`/backend/portfolio`) envoie les comptes (`authorized`), les soldes (`balance.snapshot`) et les positions (`position.snapshot`) : ISIN, nom, quantité, prix moyen, dernier cours, devise, valeur. Il n'annonce pas sa fin : on contrôle que les positions redonnent la valeur du compte.
- **Historique** : un tableau HTML, page par page, avec deux dates, libellé, opération, quantité, cours et montant net. **Ni ISIN, ni frais à part**. Échantillon de 2022, profondeur inconnue.
- **Avis d'opéré** : du texte régulier, avec ISIN, quantité, cours, brut, courtage, taxe et heure. L'utilisateur peut en avoir des centaines, un par jour d'opération.
- **Stabilité** : mauvaise. La page du portefeuille a changé d'adresse en décembre 2026 et a cassé le connecteur de Picsou ([ticket 1726](https://github.com/Picsou-Finance/picsou-finance/issues/1726)). Il faut prévoir des réparations.

## 3. Ce que je propose

- **D1 — La connexion se fait sur la vraie page de Bourse Direct**, dans une fenêtre ouverte par Vigie. Vigie ne voit, ne demande et ne garde jamais le mot de passe. Elle garde la session. Cette fenêtre n'a accès à aucune commande de Vigie.
- **D2 — Lecture seule.** Une liste fermée d'adresses, vérifiée par un test comme pour Trade Republic. Aucun ordre, aucun virement.
- **D3 — Tout ou rien.** Si les positions ne redonnent pas la valeur du compte, la dernière lecture complète reste affichée, avec sa date.
- **D4 — Peu d'appels.** Une lecture à l'ouverture, puis à la demande ou à intervalle long. Session finie : Vigie propose de se reconnecter et n'insiste jamais seule.
- **D5 — L'historique relie un libellé à un ISIN** par les positions détenues, puis par ce que Vigie connaît. Sinon, l'utilisateur choisit, comme pour XTB. Jamais de choix silencieux.
- **D6 — Le PDF en secours** pour les titres déjà vendus, les frais et les taxes. Le lecteur de PDF de Linxea pourrait servir, si les polices de ces PDF sont du même type.
- **D7 — Les pages de Trade Republic**, sans page propre. PEA et compte-titres sont déjà connus de Vigie ; le PEA-PME, avec son propre plafond, ne l'est pas.

Pas de migration prévue, sauf pour distinguer le PEA-PME.

## 4. Les lots

| Lot | Contenu | Arrêt si |
|---|---|---|
| 153 | **Essai** hors de Vigie avec le vrai compte : l'utilisateur se connecte, on relève le flux, l'historique, la durée de la session. `docs/bourse-direct.md`, échantillons inventés | la session ne tient pas, ou la page refuse la fenêtre |
| 154 | Maquette : ajout, reconnexion, session finie | non validée |
| 155 | Fenêtre de connexion, session, liste fermée d'adresses | — |
| 156 | Comptes, espèces, positions, cours | — |
| 157 | Historique et association des titres | l'historique est trop court : passer par les PDF |
| 158 | Avis d'opéré PDF, plusieurs à la fois | — |
| 159 | Pages, photographies, documents, livraison | — |

Après le lot 156, Vigie montre déjà valeur, espèces et gains en cours. Le Bilan, la Fiscalité et les Frais attendent les lots 157 et 158.

## 5. Ce qu'il faut de l'utilisateur

1. Accepter ou non la réserve sur les mentions légales.
2. Dire quels comptes il a chez Bourse Direct : PEA, PEA-PME, compte-titres, et s'il a des positions au SRD, que cette étude ne couvre pas.
3. Pour le lot 153, se connecter lui-même. Ses données restent hors du dépôt, qui est public.

## 6. Seconde recherche (29 décembre 2026)

L'utilisateur n'est pas convaincu par la connexion à l'espace client. Autres voies cherchées :

- **API réglementée (DSP2)** : aucun portail trouvé pour Bourse Direct. Cette directive vise les comptes de paiement, pas les PEA ni les comptes-titres.
- **Powens** : a un connecteur Bourse Direct. L'espace d'essai gratuit accepte de vrais comptes d'après plusieurs projets de particuliers, mais [Powens le réserve aux tests](https://docs.powens.com/api-reference/overview/fair-usage-policy) ; la production passe par un contrat. Les identifiants sont confiés à Powens. Des ETF arrivent [sans prix ni valorisation, sans correction prévue](https://community.finary.com/t/bourse-direct-etf-absent-du-portefeuille-malgre-la-synchronisation-ie000ov4xwa3/41234). Un projet note que les opérations n'y portent pas le titre concerné. [Invvest l'a abandonné](https://community.invvest.co/t/changement-synchro-bourse-direct-via-invvest-connect/5072) pour Bourse Direct en janvier 2026, pour instabilité.
- **SnapTrade** : Bourse Direct n'apparaît pas dans ce qui a été trouvé.
- **Accès d'un tiers** : le [dossier Direct Securities](https://gestion.directsecurities.fr/pdf/DSouvCompte.pdf), marque de Bourse Direct, contient une autorisation qui ouvre un « accès séparé », en simple consultation, avec transmission de fichiers d'opérations. L'ouverture de compte en ligne propose une case semblable. Le texte vise un partenaire de l'entreprise : rien ne dit qu'un particulier puisse l'obtenir pour lui-même.
- **E-mail** : rien trouvé sur un envoi des avis d'opéré en pièce jointe.

### Le fichier, sans la corvée

Vigie surveillerait un dossier choisi (Téléchargements, par exemple) et importerait seule les PDF de Bourse Direct. D'après la FAQ, le **relevé de compte mensuel** reprend toutes les opérations du mois : un téléchargement par mois suffirait. Son contenu exact (ISIN, frais) reste à vérifier sur un vrai fichier ; sinon, ce sont les avis d'opéré. Les cours viennent de Yahoo, comme pour XTB.
