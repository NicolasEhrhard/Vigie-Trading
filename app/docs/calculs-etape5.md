# Calculs et conventions de l'étape 5

## Base de données (version 5)

Avant toute recette avec des données réelles : fermer Vigie, puis copier `%APPDATA%\mon-suivi` (le fichier de base et ses voisins `-wal` et `-shm`). Pour revenir en arrière : fermer Vigie, remettre ces fichiers, réinstaller la version précédente. Une Vigie plus ancienne que la base refuse de l'ouvrir à partir de cette version.

La migration se fait dans une seule transaction : en cas d'échec, la base reste en version 4.

## Mémoire des attentes

- Rien n'est écrasé. Une observation reçue est ajoutée si elle diffère de la dernière connue à ce moment : A, puis B, puis A sont trois lignes.
- Une ligne importée garde à part la date écrite dans le fichier et l'instant de l'import ; elle n'est jamais présentée comme observée par Vigie.
- L'archivage des réponses Yahoo est désactivé par défaut. À l'activation, le cache existant est lu une fois, daté de sa vraie réception ; un symbole partagé par plusieurs titres est écarté et compté.
- L'effacement se fait titre par titre, avec confirmation.
