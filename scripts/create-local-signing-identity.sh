#!/bin/bash
# Creates a self-signed code-signing certificate "CraftVoice Local Signing" in the login
# Keychain, so every local build and update keeps the same signature and macOS keeps the
# permissions (Accessibility, Microphone) across updates. No Apple account needed.
# macOS asks once for the user's password to trust the certificate for code signing.
set -euo pipefail
NAME="CraftVoice Local Signing"
if security find-identity -v -p codesigning | grep -q "$NAME"; then
  echo "Identity \"$NAME\" already exists."; exit 0
fi
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
# Already imported earlier but not trusted yet: only redo the trust step.
if security find-certificate -c "$NAME" -p > "$TMP/cert.pem" 2>/dev/null && [ -s "$TMP/cert.pem" ]; then
  security add-trusted-cert -r trustRoot -p codeSign \
    -k "$HOME/Library/Keychains/login.keychain-db" "$TMP/cert.pem"
  security find-identity -v -p codesigning | grep "$NAME"
  exit 0
fi
cat > "$TMP/cert.cnf" <<CNF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $NAME
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CNF
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -keyout "$TMP/key.pem" -out "$TMP/cert.pem" -config "$TMP/cert.cnf" 2>/dev/null
PASS=$(/usr/bin/openssl rand -hex 16)
/usr/bin/openssl pkcs12 -export -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
  -name "$NAME" -out "$TMP/identity.p12" -passout "pass:$PASS"
security import "$TMP/identity.p12" -k "$HOME/Library/Keychains/login.keychain-db" \
  -P "$PASS" -T /usr/bin/codesign >/dev/null
# Trust it for code signing only (macOS asks for the user's password here).
security add-trusted-cert -r trustRoot -p codeSign \
  -k "$HOME/Library/Keychains/login.keychain-db" "$TMP/cert.pem"
security find-identity -v -p codesigning | grep "$NAME"
