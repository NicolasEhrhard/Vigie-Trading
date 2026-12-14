# Calculs et conventions de l'étape 5

## Base de données (version 5)

Avant toute recette avec des données réelles : fermer Vigie, puis copier `%APPDATA%\mon-suivi` (le fichier de base et ses voisins `-wal` et `-shm`). Pour revenir en arrière : fermer Vigie, remettre ces fichiers, réinstaller la version précédente. Une Vigie plus ancienne que la base refuse de l'ouvrir à partir de cette version.

La migration se fait dans une seule transaction : en cas d'échec, la base reste en version 4.

## Mémoire des attentes

- Rien n'est écrasé. Une observation reçue est ajoutée si elle diffère de la dernière connue à ce moment : A, puis B, puis A sont trois lignes.
- Une ligne importée garde à part la date écrite dans le fichier et l'instant de l'import ; elle n'est jamais présentée comme observée par Vigie.
- L'archivage des réponses Yahoo est désactivé par défaut. À l'activation, le cache existant est lu une fois, daté de sa vraie réception ; un symbole partagé par plusieurs titres est écarté et compté.
- L'effacement se fait titre par titre, avec confirmation.

## Attendu, publié, écart (§ 5.1)

- Attendu retenu : la dernière observation de la même période connue **avant** l'annonce. Quand seule la date est connue, au plus la veille (heure de Paris). Priorité : observé par Vigie, importé, saisi, puis « historique fourni » par la source. Une estimation personnelle est montrée mais jamais prise comme attendu.
- Publié retenu : le premier chiffre publié ; les chiffres différents ensuite sont des retraitements montrés à part.
- Comparaison suspendue si les devises diffèrent, si les bases comptables diffèrent, ou si deux sources différentes ne précisent pas la base.
- Écart en % = 100 × (publié − attendu) / |attendu| ; attendu nul : écart absolu seul ; marges en points.
- Réaction : dernière clôture terminée avant le jour de l'annonce → première clôture terminée après, puis 5e et 20e séances. Comparateur sans dividendes et dans la même devise (S&P 500, CAC 40, Euro Stoxx 50), pris **aux mêmes dates** ; sinon rien.
- Révisions à 7, 30 et 90 jours : dernier relevé connu à la borne, avec sa date.
- Limite : une division d'actions entre l'estimation et le résultat n'est pas détectée.

## Dans 12 mois (remplace les scénarios saisis du § 5.3)

- Passé : variation du cours sur 12 mois à partir de chaque séance des 10 dernières années (place choisie, ajustée des divisions par la source). Mauvais, milieu, bon = 10e, 50e et 90e centiles ; « en baisse n fois sur 10 » = part des fenêtres négatives. Il faut au moins 2 ans de départs, soit 3 ans de cours. Les fenêtres se recouvrent : ce ne sont pas des tirages indépendants.
- Analystes : objectifs bas, moyen et haut de Trade Republic, en euros, comparés au cours en euros ; absents sans cours en euros.
- Effet sur la ligne : quantité détenue × cours en euros × variation. Variation de prix uniquement ; le change d'une place étrangère n'est pas compris dans le passé.

## Le dollar, sur un an (remplace le Radar du § 5.4)

- Actions détenues dont l'ISIN commence par US, valorisées au cours en euros : V.
- Effet = V × (1 − taux de maintenant / taux d'il y a 12 mois), taux en dollars pour un euro (Yahoo, `EURUSD=X`, dernière clôture et clôture au plus 7 jours avant la date anniversaire).
- Suppose les titres tenus toute l'année : c'est l'effet sur ce qui est détenu aujourd'hui, pas le résultat de change réalisé. Les fonds et les actions non américaines cotées en dollars ne sont pas comptés.

## Simulations (§ 5.5 et § 5.6)

- Chaque euro appartient à une seule fraction : ligne directe, composant d'un fonds, ou résidu inconnu. Poids du fichier en % (4 = 0,04) ; total au-delà de 100,1 % refusé, l'arrondi toléré est retiré au prorata.
- Règle la plus précise d'abord (ligne ou société, secteur, classe, tout) ; même niveau et valeurs différentes : calcul bloqué. Fonds entier et contenu visés ensemble : bloqué.
- Change : `(1 + local) × (1 + devise) − 1` sur les lignes désignées par l'utilisateur.
- Relecture : poids actuels, rendements de prix sans dividendes, conversion au change des deux bornes (`EURxxx=X`). Ligne exclue si la série commence après le début, si une borne manque à plus de 10 jours ou s'il y a un trou de plus de 15 jours. Sans couverture totale, seul l'apport des lignes couvertes est montré.

## Miroir (§ 5.8)

- Cycle : par compte et ISIN, de la quantité nulle au retour à zéro (1e-6 près). Résultat = produit des ventes (retenue fiscale rajoutée) − coût des achats, frais compris. Dividendes à part.
- Référence passive : apports = achats non couverts par ce que les ventes et dividendes du compte ont rendu (les entrées d'argent d'un jour avant ses achats) ; titres reçus comptés à leur valeur. Parts = apport ÷ clôture de la référence (au plus 7 jours avant). Rendement : taux interne des apports datés et de la valeur finale, à partir d'un an.
- Groupes : hausse de plus de 10 % sur 20 séances, sinon achat sous le prix de revient, sinon autre ; marché agité : clôture de la veille à 10 % ou plus sous le plus haut des 60 séances.
