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

## Projection (`projection::simulate`, `projection::project`)

Remplace les objectifs prévus au départ, à la demande de l'utilisateur après essai (15/12/2026, maquette `maquettes/projection.html`).

Mois par mois, du mois suivant aujourd'hui à décembre de l'horizon : gain du mois `valeur × m`, puis versement mensuel jusqu'à l'année choisie incluse, puis un douzième du retrait annuel à partir de l'année choisie, jamais plus que ce qui reste. L'année en cours est partielle.

- **Ce que les retraits enlèvent** : valeur finale sans retraits − valeur finale avec.
- **Retraits couverts** : première année où les gains de l'année atteignent ce qui est retiré cette année-là.
- **Retrait sans entamer le capital** : valeur au début des retraits × taux.
- **Fourchette** : même calcul à taux − 2 et + 2 points.
- **Moyennes proposées** : rendement annuel moyen du périmètre (Bilan), et cours en euros de l'iShares Core MSCI World (EUNL.DE) en cache, sur 10 ans, 20 ans et toute la série.

Exemple testé : 27 000 €, 300 €/mois jusqu'en 2034, 3 000 €/an dès 2027, 6,8 %, horizon 2055 → 71 454 € (332 422 € sans retraits), gains ≥ retraits dès 2033, 1 836 €/an sans entamer le capital. Aucun taux n'est proposé par défaut : 0 % tant que rien n'est saisi. Les hypothèses restent sur l'ordinateur (stockage local de la fenêtre), hors base, exports et requêtes à Claude.

## Répartition cible (`domain/allocation.rs`)

Réel en pour cent de la valeur du périmètre, ETF ventilés pour Secteur et Pays. La part non ventilée (« ETF (sans détail) », « ETF (pays non communiqués) », « Non classé ») reste sur sa propre ligne, sans cible. Écart = réel − cible, en points et en euros. Un libellé du réel absent de la cible va dans « Autre » si la cible en a un, sinon sa cible vaut 0 %.

Exemple testé : 50 000 € (30 000 ETF, 12 000 actions, 8 000 crypto), cible 70 / 20 / 10 → −10 points (−5 000 €), +4 points (+2 000 €), +6 points (+3 000 €).
