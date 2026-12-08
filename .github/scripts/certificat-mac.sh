#!/bin/bash
# Installe le certificat de signature de Vigie sur le Mac de GitHub, avant la construction.
#
# Pourquoi : le trousseau de macOS reconnaît une application à sa signature. Sans certificat,
# la signature change à chaque version, et macOS redemande le mot de passe du trousseau après
# chaque mise à jour. Signée avec ce certificat, toujours le même, Vigie reste reconnue et
# « Toujours autoriser » tient d'une version à l'autre.
#
# Le certificat est fait maison (pas de compte Apple payant) : il ne supprime pas la
# manipulation du premier lancement (voir app/docs/mac.md).
#
# Secrets du dépôt : MAC_CERTIFICAT (le .p12 en base64) et MAC_CERTIFICAT_MOT_DE_PASSE.
set -euo pipefail

: "${MAC_CERTIFICAT:?Secret MAC_CERTIFICAT manquant (voir app/docs/mac.md)}"
: "${MAC_CERTIFICAT_MOT_DE_PASSE:?Secret MAC_CERTIFICAT_MOT_DE_PASSE manquant (voir app/docs/mac.md)}"

NOM="Vigie Signature"
TROUSSEAU="$RUNNER_TEMP/signature.keychain-db"
P12="$RUNNER_TEMP/certificat.p12"
PEM="$RUNNER_TEMP/certificat.pem"
MOT_DE_PASSE_TROUSSEAU="$(uuidgen)"

echo "$MAC_CERTIFICAT" | base64 --decode > "$P12"

security create-keychain -p "$MOT_DE_PASSE_TROUSSEAU" "$TROUSSEAU"
security set-keychain-settings -lut 21600 "$TROUSSEAU"
security unlock-keychain -p "$MOT_DE_PASSE_TROUSSEAU" "$TROUSSEAU"
security import "$P12" -k "$TROUSSEAU" -P "$MAC_CERTIFICAT_MOT_DE_PASSE" -f pkcs12 -T /usr/bin/codesign
# codesign peut se servir de la clé sans fenêtre de confirmation.
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$MOT_DE_PASSE_TROUSSEAU" "$TROUSSEAU" > /dev/null
# Le trousseau temporaire rejoint la liste où codesign cherche.
security list-keychains -d user -s "$TROUSSEAU" $(security list-keychains -d user | tr -d '"')

# Un certificat fait maison n'est approuvé par personne : on l'approuve sur ce Mac pour la
# signature de code, sinon codesign ne le retient pas comme identité valable.
security find-certificate -c "$NOM" -p "$TROUSSEAU" > "$PEM"
sudo security add-trusted-cert -d -r trustRoot -p codeSign -k /Library/Keychains/System.keychain "$PEM"

rm -f "$P12" "$PEM"

security find-identity -v -p codesigning "$TROUSSEAU"
