# Calculs de l'étape 6

Tous les calculs sont en Rust (`src-tauri/src/domain/`), sans réseau. Taux annuels en pour cent, versements en fin de mois, taux mensuel équivalent `m = (1 + r)^(1/12) − 1`.

## Coût des frais (`projection::with_and_without_fees`)

```
sans frais = V × (1 + r)^H                 (avec versements : même formule mois par mois)
avec frais = V × ((1 + r) × (1 − t))^H
coût       = sans frais − avec frais
```

Exemple testé : 10 000 €, 5 %, 30 ans → 43 219,42 € sans frais ; 2 519,35 € de frais à 0,20 %, 1 529,13 € à 0,12 %, 898,46 € à 0,07 %.

Le versement mensuel est réparti entre les ETF dont les frais sont connus, au prorata de leur valeur. Les frais d'ordres des 12 derniers mois, si l'option est cochée, sont traités comme un versement annuel perdu, réparti sur les mois et capitalisé au même taux.

Le changement de fonds affiche les frais du dernier ordre payé et, hors PEA, l'impôt d'une vente immédiate au taux forfaitaire réglé dans Fiscalité (12,8 % + 18,6 % par défaut en 2026) sur le gain latent positif.

## Objectifs (`domain/goals.rs`)

```
valeur projetée      = V0 × (1+m)^N + C × ((1+m)^N − 1) / m
versement nécessaire = (cible − V0 × (1+m)^N) × m / ((1+m)^N − 1), au moins 0
date d'atteinte      = premier mois où la valeur atteint la cible, 60 ans au plus
euros d'aujourd'hui  = valeur ÷ (1 + inflation)^(N/12)
```

Exemple testé : 20 000 €, 300 €/mois, 10 ans → 64 158,93 € (2 %), 78 886,84 € (5 %), 97 215,78 € (8 %) ; 64 714,69 € d'aujourd'hui à 2 % d'inflation ; 436,78 €/mois pour 100 000 € à 5 %.

La trajectoire prévue part de la valeur figée à la création. Chaque révision s'applique à partir de son jour, en repartant des valeurs prévues, si bien qu'elle ne réécrit jamais ce qu'une révision antérieure avait prévu. La projection affichée part de la valeur réelle d'aujourd'hui.

Versements réels : argent investi du Bilan (achats moins ventes) depuis la création. Rendement approché : `(valeur − départ − versements) ÷ (départ + versements ÷ 2)`, comparé au même calcul sur la trajectoire centrale.

## Répartition cible (`domain/allocation.rs`)

Réel en pour cent de la valeur du périmètre, ETF ventilés pour Secteur et Pays. La part non ventilée (« ETF (sans détail) », « ETF (pays non communiqués) », « Non classé ») reste sur sa propre ligne, sans cible. Écart = réel − cible, en points et en euros. Un libellé du réel absent de la cible va dans « Autre » si la cible en a un, sinon sa cible vaut 0 %.

Exemple testé : 50 000 € (30 000 ETF, 12 000 actions, 8 000 crypto), cible 70 / 20 / 10 → −10 points (−5 000 €), +4 points (+2 000 €), +6 points (+3 000 €).
