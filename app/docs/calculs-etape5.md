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

## Scénarios (§ 5.3)

- Valeur moyenne V = Σ p × prix ; variation à l'échéance = 100 × (V / P − 1) ; probabilité de perte = Σ p des prix strictement sous P. Variation de prix uniquement : ni dividende, ni change, ni impôt, ni frais, aucune annualisation.
- Probabilités en points de base, somme exacte à 10 000 ; aucune renormalisation.
- Rien n'est enregistré sans « Enregistrer » ; chaque enregistrement est une nouvelle version, refusée si une autre a été écrite entre-temps. Les cibles d'une version ne changent jamais.
- Comparaison avec aujourd'hui suspendue si la devise diffère, ou si le cours enregistré s'écarte de plus de 20 % de ce que la série dit maintenant du même jour (division).
- À l'échéance, la première clôture terminée à partir de cette date est figée, avec son décalage.

## Radar (§ 5.4)

- Variation : dernière valeur contre la dernière connue à la date cherchée (1 mois = 30 jours, 3 mois = 91, 1 an = 365). Au-delà de 7 jours d'écart (quotidien) ou d'un mois manquant (mensuel), pas de variation. Taux : `100 × (final − initial)` en points de base ; EUR/USD en variation relative.
- Fraîcheur : 5 jours civils après une séance (quotidien), 45 jours après la fin du mois (mensuel), réglable par série.
- Pente 10 ans − 2 ans à date commune ; France − Allemagne au dernier mois commun. Courbe : les seules maturités connues à la même date.

## Sensibilité au 10 ans américain (facultative)

- Rendements hebdomadaires de tous les comptes, corrigés des apports et retraits, contre la variation hebdomadaire du 10 ans US ; 52 semaines terminées au plus, 40 paires au moins, variances non nulles.
- Pente en points de rendement pour +100 pb, corrélation, période. « Instable » si la pente des 26 dernières semaines est de sens opposé. Jamais reprise dans un stress.

## Simulations (§ 5.5 et § 5.6)

- Chaque euro appartient à une seule fraction : ligne directe, composant d'un fonds, ou résidu inconnu. Poids du fichier en % (4 = 0,04) ; total au-delà de 100,1 % refusé, l'arrondi toléré est retiré au prorata.
- Règle la plus précise d'abord (ligne ou société, secteur, classe, tout) ; même niveau et valeurs différentes : calcul bloqué. Fonds entier et contenu visés ensemble : bloqué.
- Change : `(1 + local) × (1 + devise) − 1` sur les lignes désignées par l'utilisateur.
- Relecture : poids actuels, rendements de prix sans dividendes, conversion au change des deux bornes (`EURxxx=X`). Ligne exclue si la série commence après le début, si une borne manque à plus de 10 jours ou s'il y a un trou de plus de 15 jours. Sans couverture totale, seul l'apport des lignes couvertes est montré.

## Miroir (§ 5.8)

- Cycle : par compte et ISIN, de la quantité nulle au retour à zéro (1e-6 près). Résultat = produit des ventes (retenue fiscale rajoutée) − coût des achats, frais compris. Dividendes à part.
- Référence passive : apports = achats non couverts par ce que les ventes et dividendes du compte ont rendu (les entrées d'argent d'un jour avant ses achats) ; titres reçus comptés à leur valeur. Parts = apport ÷ clôture de la référence (au plus 7 jours avant). Rendement : taux interne des apports datés et de la valeur finale, à partir d'un an.
- Groupes : hausse de plus de 10 % sur 20 séances, sinon achat sous le prix de revient, sinon autre ; marché agité : clôture de la veille à 10 % ou plus sous le plus haut des 60 séances.
