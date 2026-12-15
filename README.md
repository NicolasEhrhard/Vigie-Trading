# Vigie

*Elle veille, sans agir.*

Vigie est une application de bureau pour Windows qui suit et analyse un compte Trade Republic (PEA, compte-titres, crypto-monnaies) : liste des titres et graphiques des cours, bilan du portefeuille, fiche détaillée d'un titre, estimation fiscale, actualités, et analyses par Claude.

**Vigie ne passe aucun ordre de bourse.** Elle ne contient aucune fonction d'achat, de vente, de plan d'épargne ou de virement.

## À savoir

- Projet personnel, sans lien avec Trade Republic. Il utilise un accès non officiel qui peut cesser de fonctionner à tout moment.
- Toutes les données restent sur l'ordinateur. Le téléphone, le code PIN et les clés sont gardés dans le coffre sécurisé de Windows.
- Les actualités sont désactivées au départ. Une fois activées, Vigie interroge le flux de Google Actualités : Google reçoit le nom des actions et des cryptos détenues (et de celles dont la fiche est ouverte), jamais une quantité ni un montant. Ce flux est prévu par Google pour un usage personnel et non commercial.
- Les chiffres (gains, fiscalité) sont calculés par l'application et peuvent différer des relevés officiels. L'estimation fiscale est indicative.
- Claude décrit et explique ; il ne donne pas de conseil d'investissement.
- Les cas à 12 mois et les simulations décrivent le passé ou tes hypothèses ; ce ne sont pas des prévisions.
- Les projections des frais et du portefeuille reposent sur les taux que tu saisis : Vigie n'en choisit aucun. La liste des ETF d'un même indice compare des faits publics datés ; elle ne désigne aucun fonds.

## Ce qui marche, et à quelles conditions

| Fonction | Sans rien configurer | Conditions |
|---|---|---|
| Attentes et résultats | chiffres de Yahoo quand il en a | saisie ou import pour le reste ; conservation des attentes à activer |
| Dans 12 mois | oui, hors ligne | 3 ans de cours, ou des objectifs d'analystes |
| Effet du dollar sur un an | non | actions américaines détenues |
| Cycles, décisions par groupe | oui, hors ligne | référence passive : cours de l'indice disponibles |
| Depuis ta dernière visite | oui, hors ligne | tuile à ajouter ; ne voit que ce que Vigie a déjà |
| Ce que tes frais coûteront | oui, hors ligne | frais courants donnés par Trade Republic ; équivalents pour 5 indices courants (catalogue daté) |
| Projection | oui, hors ligne | rendements passés proposés : 1 an d'historique, ou cours de l'indice déjà chargés |
| Ma cible | oui, hors ligne | secteur et pays : seulement la part des ETF que Vigie sait ventiler |

## Simuler une opération

Sur la fiche ou le graphique, choisir **◇ Simuler** ou appuyer sur **S**. Dans Mes titres, Mes gains ou Mes positions, utiliser le clic droit ou le bouton **•••**. Échap ferme le panneau.

Le compte sélectionné détermine la quantité disponible et le prix de revient. Le poids direct du titre regroupe tous les comptes. Sans saisie de liquidités, le poids est calculé sur le seul capital investi, qui varie avec le montant de l'opération. Avec des liquidités, le total inclut le solde saisi et reste constant. Les cours sont figés pour la simulation. Les estimations excluent frais et impôts.

Le journal de chaque titre est enregistré localement sur demande. **Analyser avec Vigie** transmet à Claude le scénario, les chiffres clés disponibles, des titres d'actualité et jusqu'à six opérations sur ce titre. Les notes personnelles et la conversation en cours restent en dehors de cette demande.

Les tests de calcul se lancent depuis `app` avec `node --experimental-strip-types --test scripts/simulation.test.mjs` (Node 22.6 ou supérieur). Pour le test d'interface, lancer `npm run dev` puis ouvrir `/scripts/simulation.html` sur le serveur local. Les réponses de Tauri et de Claude y sont simulées.

## Installer

Télécharger l'installeur `Vigie_<version>_x64-setup.exe` de la dernière [version publiée](../../releases/latest).

## Construire

Il faut Node.js 22, Rust (stable) et les outils de compilation C++ de Visual Studio (voir `PLAN.md` § 3.1).

```
cd app
npm ci
npm run tauri build
```

L'installeur est écrit dans `app/src-tauri/target/release/bundle/nsis/`.

## Licence

Aucune licence : tous droits réservés.
