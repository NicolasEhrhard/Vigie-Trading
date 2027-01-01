# Étude, étape 18 : BoursoBank (ex-Boursorama)

> **En pause depuis le 01/01/2027**, faute de compte de bourse pour vérifier les positions et l’historique. Acquis : la connexion directe marche. Pour reprendre : relancer l’outil du lot 169.
>
> **Comptes bancaires, à la demande de l’utilisateur le 01/01/2027.** Maquette : [maquettes/boursobank-banque.html](maquettes/boursobank-banque.html) (Comptes, Dépenses, Épargne). Étude à part : [PLAN-19](PLAN-19.md). Essai fait le 01/01/2027 (`bourso_discovery -- banque`) :
> - connexion sans téléphone, solde et opérations lus, aucune ligne illisible ;
> - les lignes ont une catégorie et un état « autorisation » (`list-operation-item__category`, `--authorization`).

Étude du 1er janvier 2027, **reprise le même jour** après une seconde recherche, **à valider**. Aucun code. Point de départ : `main`, Vigie 0.14.8, SQLite v16. Demande de l'utilisateur : ajouter Boursorama « comme Trade Republic ». Seuls le PEA et le compte-titres sont concernés, pas les comptes bancaires.

## Verdict

**Oui, comme Trade Republic, et sans fichier** : identifiant et mot de passe dans Vigie, confirmation sur le téléphone, puis lecture directe. Positions, espèces **et historique complet** semblent accessibles.

La première version de cette étude proposait d'ouvrir le site dans une fenêtre et doutait de l'historique. Quatre projets publics montrent mieux :

| Projet | Ce qu'il prouve | Essayé sur un vrai compte |
|---|---|---|
| [Picsou](https://github.com/Picsou-Finance/picsou-finance/blob/HEAD/docs/features/bourso-bank.md) | connexion sans navigateur ; PEA de 9 positions, avec ISIN, au centime près ; une version en Rust | oui, août 2026 d'après sa documentation ; corrigé jusqu'au 22 décembre 2026 |
| [boursocli](https://github.com/ThomasMarcelin754/boursocli) | page des mouvements du PEA et du compte-titres avec **ISIN, quantité et cours** ; liste des documents | 12 commandes en mai 2026 ; celle des mouvements n'est pas dans cette liste |
| [BoursoTrack](https://github.com/kurama/boursotrack) | télécharge seul les **avis d'opéré**, par tranches de deux ans, et en tire les achats et les ventes d'un PEA | l'auteur s'en sert ; rien de plus précis |
| [bourso-api](https://github.com/azerpas/bourso-api) | la connexion en Rust, licence MIT | oui, entretenu |

Rien n'a encore été essayé par Vigie.

## 1. Les voies comparées

| Voie | Sans fichier | Positions | Historique | Verdict |
|---|---|---|---|---|
| **Connexion directe, comme Trade Republic** | oui | oui, avec ISIN | oui : mouvements et avis d'opéré | **recommandé** |
| Vraie page du site dans une fenêtre de Vigie | oui | oui | oui | plan B : Vigie ne voit pas le mot de passe, mais c'est moins fluide |
| Reprendre la session de Chrome (boursocli) | oui | oui | oui | écarté : lire les cookies d'un navigateur est intrusif et fragile |
| API officielle (DSP2) | oui | non | non | réservée aux prestataires agréés et aux comptes de paiement |
| Powens, utilisé par Finary | oui | oui | à venir chez Finary | écarté : identifiants confiés à un tiers ; PEA reçus sans leurs titres en novembre 2026 |
| CSV des positions | non | oui | non | secours |
| CSV des mouvements du PEA | non | non | six mois au plus, d'après un forum en 2025 | inutile |

## 2. Ce que Vigie lirait

| Donnée | Source | Détail |
|---|---|---|
| Comptes | tableau de bord | PEA, PEA-PME, compte-titres. Les comptes bancaires sont sautés, jamais gardés |
| Espèces, total, gain, versements | résumé JSON | `cash`, `valuation`, `total`, `gainLoss`, `contribution` (à comparer avec les vrais versements) |
| Positions | même résumé | **ISIN**, nom, quantité, prix de revient, cours, valeur, gain. Un PEA en gestion profilée range ses lignes dans `funds` |
| Mouvements | page `/mouvements` du compte | deux dates, opération, titre et ISIN, montant, quantité, cours. Profondeur inconnue |
| Achats et ventes | avis d'opéré, PDF | ISIN, heure, cours, commission, taxe, montant net, change. Le titre du document contient déjà l'ISIN |
| Dividendes | relevés de coupons, PDF | brut, crédit d'impôt, prélèvements, net |
| Opérations sur titres, fiscalité | pages du compte | vues dans boursocli ; utiles plus tard |

Les mouvements donnent toutes les sortes d'opérations, versements compris ; les PDF apportent les frais et remontent plus loin. Les deux se contrôlent l'un l'autre, et doivent redonner les quantités détenues.

## 3. La connexion

1. L'utilisateur saisit son identifiant et son mot de passe dans Vigie.
2. Vigie lit le clavier virtuel : dix images fixes, dans un ordre qui change. Si une seule n'est pas reconnue, **elle n'envoie rien**.
3. BoursoBank peut demander une validation dans son application. Vigie attend, comme pour Trade Republic. Sur un appareil déjà connu, elle n'est souvent pas demandée.
4. La session reste dans le coffre de Windows. La durée d'une session est inconnue : c'est le premier point à mesurer.

Entre deux lectures, les cours viennent de Yahoo, comme pour XTB : une session finie n'éteint ni la valeur, ni les graphiques.

## 4. Les réserves

- **Le mot de passe ouvre aussi la banque.** Les [conditions générales](https://www.boursorama.com/content/pdf/conditions-generales/conditions-generales.pdf) (Titre I, art. 3.2) engagent à « ne jamais divulguer » ses identifiants. Vigie tourne sur l'ordinateur de l'utilisateur et n'envoie rien ailleurs, mais BoursoBank peut y voir un manquement. Les conditions du site lui-même n'ont pas pu être lues.
- **Trop d'erreurs bloquent l'accès** : un seul essai par saisie, jamais de nouvel essai automatique.
- **Le site change** : au moins quatre réparations de bourso-api en 2026. Vigie doit alors garder la dernière lecture et le dire clairement.
- **Pages intercalées** : prévention de la fraude, choix d'identité pour un compte professionnel. Vigie demande d'aller les valider sur le site et ne coche rien à la place de l'utilisateur.

## 5. Ce que je propose

- **D1 — La connexion du § 3**, formulaire et attente repris de Trade Republic.
- **D2 — Le mot de passe n'est pas gardé.** Il sert une fois, puis est effacé de la mémoire. Seuls la session et le numéro client sont au coffre : se reconnecter ne demande que le mot de passe. Si elle s'avère trop courte, l'utilisateur pourra choisir de garder le mot de passe, comme pour Trade Republic.
- **D3 — Lecture seule.** Liste fermée d'adresses, vérifiée par un test. Ni ordre, ni virement, ni page d'un compte bancaire.
- **D4 — Tout ou rien.** Espèces et titres doivent redonner le total. Sinon, la dernière lecture complète reste, avec sa date.
- **D5 — Historique sans fichier** : mouvements, puis avis d'opéré et coupons téléchargés par Vigie. Lentement, une seule fois ; ensuite, seulement les nouveaux. Les PDF ne sont pas gardés.
- **D6 — Les pages de Trade Republic**, sans page propre. Le Screener reste à Trade Republic.
- **D7 — Code écrit pour Vigie.** bourso-api (MIT) peut être repris en citant sa licence. Les autres servent de référence, sans copie.

Pas de migration prévue, sauf pour distinguer le PEA-PME du PEA.

## 6. Les lots

| Lot | Contenu | Arrêt si |
|---|---|---|
| 169 | **Essai** hors de Vigie, petit outil en Rust : l'utilisateur tape lui-même ses identifiants. Relever la durée de la session, le résumé, la profondeur des mouvements, un PDF de chaque sorte. `docs/boursobank.md`, échantillons inventés | connexion refusée : passer au plan B. Outil prêt le 01/01/2027 (`cargo run --example bourso_discovery`), premier essai le 01/01/2027 : connexion réussie. Positions, mouvements, documents et durée de session pas encore relevés |
| 170 | Maquette : ajout, attente du téléphone, première lecture, session finie, blocages. **Dessinée avant l’essai**, à la demande de l’utilisateur : [maquettes/boursobank.html](maquettes/boursobank.html). **Validée le 01/01/2027** | — |
| 171 | Connexion, coffre, liste fermée d'adresses | — |
| 172 | Comptes, espèces, positions, cours. **Publiable seul** | — |
| 173 | Mouvements, versements, dividendes | trop courts : les PDF portent tout |
| 174 | Avis d'opéré et coupons, téléchargés par Vigie | le lecteur de PDF de Vigie n'ouvre pas ces polices : à étendre |
| 175 | Pages, photographies, documents, livraison | — |

**Vérifications** : celles de PLAN-11 § 5, plus : clavier inconnu, mauvais mot de passe, téléphone non confirmé, session finie, page intercalée. Aucun envoi n'est répété. Aucun identifiant, aucune donnée bancaire dans la base ni dans le journal.

## 7. Ce qu'il faut de l'utilisateur

1. Accepter la connexion directe et ses réserves (§ 4), ou préférer le plan B.
2. Dire quels comptes il a : PEA, PEA-PME, compte-titres, gestion profilée. Le SRD n'est pas couvert.
3. Pour le lot 169, taper lui-même ses identifiants. Ses données restent hors du dépôt, qui est public.
