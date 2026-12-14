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
- Les cas à 12 mois, simulations et relectures historiques décrivent le passé ou tes hypothèses ; ce ne sont pas des prévisions.
- Le radar de marché n'interroge le Trésor américain et la BCE que si tu les actives.

## Ce qui marche, et à quelles conditions

| Fonction | Sans rien configurer | Conditions |
|---|---|---|
| Attentes et résultats | chiffres de Yahoo quand il en a | saisie ou import pour le reste ; conservation des attentes à activer |
| Dans 12 mois | oui, hors ligne | 3 ans de cours, ou des objectifs d'analystes |
| « Et si ? » | oui, hors ligne | cours connus pour les valeurs |
| Détail des fonds par société | non | composition à importer |
| Relecture 2008, 2020, 2022 | après chargement de l'historique | dépend de la profondeur des cours de chaque place |
| Taux, EUR/USD | non | flux à activer dans Radar |
| Calendrier macro | non | fichier CSV ou ICS à importer |
| VIX, crédit, Brent, or | liens officiels seulement | droits non établis |
| Cycles, décisions par groupe | oui, hors ligne | référence passive : cours de l'indice disponibles |
| « Mal compris ? » | le dossier local se lit sans Claude | clé API ou abonnement Claude pour la réponse |
| Depuis ta dernière visite | oui, hors ligne | tuile à ajouter ; ne voit que ce que Vigie a déjà |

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
