# Claude avec un abonnement (Claude Code)

Ajouté en 0.2.1, après `PLAN-2.md`, qui ne prévoyait que la clé API. Les deux connexions
restent disponibles, au choix dans « Réglages de Claude ».

## Principe

Pour chaque demande, le cœur lance le programme officiel `claude` installé sur le PC, en mode
non interactif, et lit ce qu'il affiche. La demande compte dans les limites de l'abonnement de
l'utilisateur.

| Demande | Particularité |
|---|---|
| Analyse d'un titre | La réponse suit le schéma de `publier_analyse` (`--json-schema`) |
| Brief du jour | Les liens du texte deviennent les sources numérotées |
| Questions | Les cinq outils sont offerts par un serveur local (`ai/mcp.rs`) |
| Test de connexion | Aucun outil, aucune donnée |

## Sécurité

- L'application ne lit, ne copie et n'enregistre **jamais** la connexion de Claude Code.
- Les variables `ANTHROPIC_*` et `CLAUDE*` héritées sont retirées (sauf `CLAUDE_CONFIG_DIR`,
  `CLAUDE_CODE_OAUTH_TOKEN` et `CLAUDE_CODE_GIT_BASH_PATH`), et la demande est arrêtée si le
  programme annonce une clé payante.
- Le programme n'a aucun outil qui lise ou écrive des fichiers ou lance des commandes : au plus
  la recherche web et les outils de l'application, en lecture seule.
- Les réglages, hooks, extensions et consignes personnelles de Claude Code sont ignorés. Le
  dossier de travail est `%APPDATA%\mon-suivi\claude-code`, vide.
- Les données du portefeuille passent par l'entrée du programme, jamais par la ligne de
  commande. Aucune session n'est enregistrée sur le disque.
- Le serveur local n'écoute que sur `127.0.0.1`, ne vit que le temps d'une question et exige un
  jeton tiré au hasard pour elle.

## Limites connues

- Anthropic indique (page d'aide « Agent SDK with your Claude plan », mise à jour du 7 octobre
  2026) que `claude -p` puise dans les limites de l'abonnement. Un changement annoncé en 2026 a
  été suspendu ; il peut revenir.
- La documentation annonce que le mode `--bare`, qui ignore la connexion par abonnement,
  deviendra le comportement par défaut de `-p`. Il faudra alors adapter `ai/claude_code.rs`.
- Les conditions ne traitent pas explicitement le cas d'une application personnelle. Elles
  interdisent de proposer la connexion Claude à d'autres personnes ou de faire passer leurs
  demandes par un abonnement : **cette connexion est réservée à l'usage de la personne dont
  c'est l'abonnement.**
- Le nombre de recherches web n'est demandé qu'en mots ; seul le nombre de tours est limité.
- Claude Code ajoute à la demande quelques informations sur le PC (version de Windows, chemin du
  dossier de travail).

## Essai de bout en bout, sans compte ni quota

Le vrai programme parle à un faux service lancé sur le PC, avec une fausse clé et un dossier de
réglages vide. Dans un premier terminal, depuis `app` :

```powershell
node scripts/faux-service-claude.cjs 4599
```

Dans un second, depuis `app\src-tauri` :

```powershell
$env:VIGIE_CLAUDE_EXE = "$env:USERPROFILE\.local\bin\claude.exe"
```

```powershell
$env:VIGIE_FAKE_URL = "http://127.0.0.1:4599"
```

```powershell
cargo test the_three_requests_go_through_claude_code -- --ignored
```

Validé le 2026-12-01 avec Claude Code 2.1.330 (celui livré avec l'application Claude de
bureau). À relancer après une mise à jour si une demande échoue.
