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
