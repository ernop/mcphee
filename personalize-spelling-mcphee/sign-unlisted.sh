#!/usr/bin/env bash
# Builds assets, lints an allowlisted extension bundle, and signs an unlisted XPI via AMO.
# Reads AMO_JWT_ISSUER and AMO_JWT_SECRET from ./amo-credentials.local (never logged or bundled).
set -euo pipefail

DEST="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
CREDS="$DEST/amo-credentials.local"
ARTIFACTS="$DEST/web-ext-artifacts"

if [[ ! -f "$CREDS" ]]; then
  echo "ERROR: AMO credentials not found at $CREDS" >&2
  exit 1
fi

ISS="$(grep '^AMO_JWT_ISSUER=' "$CREDS" | head -1 | cut -d= -f2- | tr -d '\r\n' | sed 's/[[:space:]]*$//')"
SEC="$(grep '^AMO_JWT_SECRET=' "$CREDS" | head -1 | cut -d= -f2- | tr -d '\r\n' | sed 's/[[:space:]]*$//')"
if [[ -z "$ISS" || -z "$SEC" ]]; then
  echo "ERROR: AMO_JWT_ISSUER or AMO_JWT_SECRET missing in $CREDS" >&2
  exit 1
fi
if [[ "${#SEC}" -ne 64 ]]; then
  echo "ERROR: AMO_JWT_SECRET length is ${#SEC}, expected 64 hex chars" >&2
  exit 1
fi

"$DEST/build.sh"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

RUNTIME_FILES=(
  manifest.json
  background.js
  content.js
  editable.js
  popup.html
  popup.js
  page.css
  mcphee.js
  mcphee.css
  icons
  vendor
)

for item in "${RUNTIME_FILES[@]}"; do
  if [[ ! -e "$DEST/$item" ]]; then
    echo "ERROR: Missing required extension asset: $DEST/$item" >&2
    exit 1
  fi
  cp -R "$DEST/$item" "$STAGE/"
done

echo "Linting staged extension bundle..."
npx --yes web-ext@latest lint --source-dir "$STAGE"

mkdir -p "$ARTIFACTS"
echo "Signing unlisted XPI on AMO..."
WEB_EXT_API_KEY="$ISS" WEB_EXT_API_SECRET="$SEC" \
  npx --yes web-ext@latest sign --channel=unlisted \
    --source-dir "$STAGE" \
    --artifacts-dir "$ARTIFACTS"

VERSION="$(node -p "require('$DEST/manifest.json').version")"
SIGNED_XPI="$(ls -t "$ARTIFACTS"/*-"$VERSION".xpi 2>/dev/null | head -n 1 || true)"
if [[ -z "$SIGNED_XPI" || ! -f "$SIGNED_XPI" ]]; then
  echo "ERROR: Expected signed XPI for version $VERSION in $ARTIFACTS" >&2
  exit 1
fi

echo "Signed XPI ready: $SIGNED_XPI"
