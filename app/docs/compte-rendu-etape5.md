# Étape 5 : compte rendu (lots 47 à 66)

2026-12-14, branche `codex/etape-5`. Rien n'a été envoyé, étiqueté ni publié.

## Livré

**0.8.0 (lots 47 à 60)** : attentes et résultats ; cas à 12 mois calculés ; effet du dollar sur un an ; « Et si ? » (chocs, compositions de fonds importées, relecture de 2008, 2020, 2022).

**0.9.0 (lots 61 à 66)** : cycles clôturés ; décisions par groupe et référence passive ; « Qu'est-ce que je pourrais avoir mal compris ? » ; tuile « Depuis ta dernière visite ».

Tout fonctionne sans clé payante, sauf la réponse de Claude.

## Changé après un premier essai (2026-12-14)

- Les scénarios à saisir sont remplacés par « Dans 12 mois », calculé.
- « Ma conviction » (lot 61) est retirée, avec les critères et revues qui en dépendaient ; le code reste dans l'historique git.
- Textes raccourcis ; les sections sans donnée sont cachées.
- Le Radar (lots 55 à 57) est retiré : des indicateurs bruts sans effet lisible. Il est remplacé par la ligne « Le dollar, sur un an » du Bilan. La sensibilité au 10 ans et le calendrier importé partent avec lui.
- Base en version 7 : sans effet depuis le retrait du Radar, gardée pour les bases d'essai déjà migrées.
- Actualités : jours, titres et âges mieux séparés.

## Couverture : ce qui manque ou dépend d'une source

| Sujet | Repli |
|---|---|
| Attentes au-delà de ce que Yahoo donne | saisie ou import |
| Composition des fonds | import d'un fichier ; sinon le fonds reste en « non détaillé » |
| Calendrier macro | import CSV ou ICS |
| VIX, crédit, Brent, or | liens officiels, droits non établis |
| Relecture historique | limitée à la profondeur des cours ; aucun indice de substitution |
| Liquidités | non suivies |
| Réponse de Claude à la contre-analyse | le dossier local reste lisible |

## Ce qui n'a pas été vérifié

- Installeur ni installé ni lancé : rien n'a été vu dans la vraie fenêtre.
- Écrans vus dans un navigateur avec des données simulées seulement.
- Aucune donnée du compte réel. Claude réel non essayé pour les nouveautés.
- Thème clair, zoom 125 et 150 %, petit écran, deux fenêtres.

## Choix à confirmer

- Un achat payé par une vente ou un dividende n'est pas compté comme un nouveau versement dans la référence passive ; les retraits ne sont pas visibles.
- Les cycles comportant des actions offertes, une division ou un prix manquant sont écartés et comptés.
- La conservation des attentes reçues est désactivée au départ.
- Seuils de la synthèse : 0,25 point de taux, 2 % d'euro-dollar, échéances à 7 jours.

## Avant de publier

1. Sauvegarder `%APPDATA%\mon-suivi\mon-suivi.db` (Vigie fermée), installer, parcourir `docs/a-valider.md`.
2. Suivre `docs/publier.md`. Les deux livraisons sont sur la même branche : publier 0.9.0 contient 0.8.0.

Détails : `docs/a-valider.md`, `docs/blocages.md`, `docs/mesures.md`, `docs/sources-etape5.md`, `docs/calculs-etape5.md`.
