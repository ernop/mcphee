#!/bin/sh
# Builds mcphee.js from src/ and copies the library + dictionaries into this
# folder so the add-on is self-contained (manifest paths must resolve inside
# the extension root). Run after any src/ or mcphee.css change, then reload
# in about:debugging.
set -e
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
DEST="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
node "$ROOT/scripts/build.js"
cp "$ROOT/mcphee.js" "$DEST/mcphee.js"
cp "$ROOT/mcphee.css" "$DEST/mcphee.css"
mkdir -p "$DEST/vendor/typo" "$DEST/vendor/wordfreq" "$DEST/vendor/names" "$DEST/vendor/etymology"
cp "$ROOT/vendor/typo/typo.min.js" "$DEST/vendor/typo/"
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
