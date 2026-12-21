# Publier une version de Vigie

Les Vigie installées vérifient au lancement, puis toutes les 6 heures, s'il existe une version plus récente dans les « Releases » du dépôt public. Une version n'est installée que si elle est signée avec la clé de signature de l'utilisateur.

## 1. Une seule fois : la clé de signature

1. Dans l'Invite de commandes, depuis le dossier `app` du dépôt :
   ```
   npx tauri signer generate -w %USERPROFILE%\.tauri\vigie.key
   ```
   Choisir un mot de passe quand il est demandé.
2. Garder `vigie.key` et son mot de passe dans un gestionnaire de mots de passe. **Sans cette clé, plus aucune mise à jour ne peut être publiée** : il faudrait réinstaller Vigie à la main avec une nouvelle clé.
3. Sur GitHub, dans le dépôt : « Settings → Secrets and variables → Actions → New repository secret », créer :
   - `TAURI_SIGNING_PRIVATE_KEY` : tout le contenu du fichier `vigie.key` ;
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` : le mot de passe.
4. La clé publique (le contenu de `vigie.key.pub`, qui n'est pas secrète) est écrite dans `app/src-tauri/tauri.conf.json`, à `plugins.updater.pubkey`.

## 2. À chaque version

1. Changer le numéro de version, le même partout :
   - `app/src-tauri/tauri.conf.json` (`version`) ;
   - `app/package.json` (`version`) ;
   - `app/src-tauri/Cargo.toml` (`version`), puis `cargo check` dans `app/src-tauri` pour mettre `Cargo.lock` à jour.
2. Écrire la section `## x.y.z` en haut de `app/NOUVEAUTES.md`, en phrases simples : c'est le texte que Vigie affiche dans sa fenêtre de mise à jour.
3. Commiter sur `main`, puis :
   ```
   git tag vx.y.z
   git push origin main vx.y.z
   ```
4. Suivre l'action « Publier une version » dans l'onglet « Actions » de GitHub. Elle construit Windows, puis Mac. À la fin, la « Release » `vx.y.z` contient l'installeur Windows, le `.dmg` Mac, les archives de mise à jour avec leurs signatures (`.sig`) et `latest.json`. Si seul le Mac échoue, Windows est déjà publié ; corriger puis relancer le job « mac » de la même exécution.
5. Les Vigie installées la proposent dans les 6 heures, ou tout de suite en cliquant sur « Vigie » et le numéro de version, en haut à gauche → « Rechercher maintenant ». Une icône verte s'y affiche dès qu'une version attend.

Si l'action échoue sur « Vérifier le numéro de version », un des trois fichiers n'a pas le même numéro que le tag. Sur « Notes de version », la section `## x.y.z` manque dans `NOUVEAUTES.md`.

## 3. Avant chaque publication

- `git status` ne doit montrer aucun fichier de `app/docs/tr-releves/` (relevés Trade Republic personnels).
- Le dépôt est public : aucun montant, titre détenu, nom ou e-mail personnel dans les fichiers commités.
