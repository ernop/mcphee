#!/bin/sh
# Copies McPhee assets verbatim into a host consumer folder, or verifies byte parity.
# Usage:
#   ./scripts/sync-hosts.sh [--data-only] <target-dir> [<target-dir> ...]
#   ./scripts/sync-hosts.sh [--data-only] --check <target-dir> [<target-dir> ...]
#
# --data-only syncs only shared linguistic data and canonical spec files (for native
# non-JS engines such as Android Rust JNI or desktop native IMEs) without copying web
# runtime files (mcphee.js, mcphee.css, mcphee_core.wasm).
set -e
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
MODE="sync"
DATA_ONLY=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --check)
      MODE="check"
      shift
      ;;
    --data-only)
      DATA_ONLY=1
      shift
      ;;
    *)
      break
      ;;
  esac
done

if [ "$#" -lt 1 ]; then
  echo "Usage: $0 [--data-only] [--check] <target-dir> [...]" >&2
  exit 2
fi

DATA_FILES="spec/rules.json spec/vocabulary.json spec/parity-fixtures.json spec/personal-style.schema.json spec/style-conformance-tests.json vendor/typo/en_US.aff vendor/typo/en_US.dic vendor/typo/en_US_2026.aff vendor/typo/en_US_2026.dic vendor/wordfreq/en-30k.txt vendor/wordfreq/en-bigrams.txt vendor/names/common-names-en.txt vendor/etymology/en-origins.txt vendor/etymology/en-thesaurus.txt vendor/etymology/README_origins.txt"
WEB_FILES="mcphee.js mcphee.css mcphee_core.wasm"
LEGACY_WEB_FILES="vendor/typo/typo.min.js"

if [ "$DATA_ONLY" -eq 1 ]; then
  FILES="$DATA_FILES"
else
  node "$ROOT/scripts/build.js" --check >/dev/null
  FILES="$WEB_FILES $DATA_FILES"
fi

FAILED=0
for DEST in "$@"; do
  if [ "$MODE" = "check" ]; then
    for F in $FILES; do
      if [ ! -f "$DEST/$F" ] || ! cmp -s "$ROOT/$F" "$DEST/$F"; then
        echo "DRIFT $DEST/$F"
        FAILED=1
      fi
    done
    for STALE in $LEGACY_WEB_FILES; do
      if [ -f "$DEST/$STALE" ]; then
        echo "STALE $DEST/$STALE (retired legacy file still present)"
        FAILED=1
      fi
    done
    if [ "$DATA_ONLY" -eq 1 ]; then
      for STALE in $WEB_FILES; do
        if [ -f "$DEST/$STALE" ]; then
          echo "STALE $DEST/$STALE (web runtime file present in --data-only target)"
          FAILED=1
        fi
      done
    fi
    if [ "$FAILED" -eq 0 ]; then
      echo "ok    $DEST matches mcphee $(node -e "console.log(require(process.argv[1]).version)" "$ROOT/package.json")"
    fi
  else
    mkdir -p "$DEST/spec" "$DEST/vendor/typo" "$DEST/vendor/wordfreq" "$DEST/vendor/names" "$DEST/vendor/etymology"
    for F in $FILES; do
      install -m 0644 "$ROOT/$F" "$DEST/$F"
    done
    for STALE in $LEGACY_WEB_FILES; do
      rm -f "$DEST/$STALE"
    done
    if [ "$DATA_ONLY" -eq 0 ] && [ -f "$DEST/CHANGELOG.md" ]; then
      cp "$ROOT/CHANGELOG.md" "$DEST/CHANGELOG.md"
    fi
    echo "Synced $DEST"
  fi
done
exit "$FAILED"
