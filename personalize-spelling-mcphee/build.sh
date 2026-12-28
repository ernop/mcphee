#!/bin/sh
# Builds mcphee_core.wasm and mcphee.js, then copies the library + WASM +
# dictionaries into this folder so the add-on is self-contained (manifest paths
# must resolve inside the extension root). Run after any core/, wasm/, src/, or
# mcphee.css change, then reload in about:debugging.
set -e
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
DEST="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
if ! node "$ROOT/scripts/build.js" --check-wasm >/dev/null 2>&1; then
  sh "$ROOT/scripts/build-wasm.sh"
fi
node "$ROOT/scripts/build.js"
install -m 0644 "$ROOT/mcphee.js" "$DEST/mcphee.js"
install -m 0644 "$ROOT/mcphee.css" "$DEST/mcphee.css"
install -m 0644 "$ROOT/mcphee_core.wasm" "$DEST/mcphee_core.wasm"
mkdir -p "$DEST/vendor/typo" "$DEST/vendor/wordfreq" "$DEST/vendor/names" "$DEST/vendor/etymology"
rm -f "$DEST/vendor/typo/typo.min.js"
cp "$ROOT/vendor/typo/en_US.aff" "$DEST/vendor/typo/"
cp "$ROOT/vendor/typo/en_US.dic" "$DEST/vendor/typo/"
cp "$ROOT/vendor/typo/en_US_2026.aff" "$DEST/vendor/typo/"
cp "$ROOT/vendor/typo/en_US_2026.dic" "$DEST/vendor/typo/"
cp "$ROOT/vendor/wordfreq/en-30k.txt" "$DEST/vendor/wordfreq/"
cp "$ROOT/vendor/wordfreq/en-bigrams.txt" "$DEST/vendor/wordfreq/"
cp "$ROOT/vendor/names/common-names-en.txt" "$DEST/vendor/names/"
cp "$ROOT/vendor/etymology/en-origins.txt" "$DEST/vendor/etymology/"
cp "$ROOT/vendor/etymology/en-thesaurus.txt" "$DEST/vendor/etymology/"
cp "$ROOT/vendor/etymology/README_origins.txt" "$DEST/vendor/etymology/"
echo "Assets built and copied. Load personalize-spelling-mcphee/manifest.json via about:debugging -> This Firefox -> Load Temporary Add-on."
