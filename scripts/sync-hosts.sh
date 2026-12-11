#!/bin/sh
# Copies the built drop-in McPhee folder (mcphee.js, mcphee.css, CHANGELOG.md,
# vendor/) verbatim into a host consumer folder, or verifies byte parity.
# Usage:
#   ./scripts/sync-hosts.sh <target-dir> [<target-dir> ...]
#   ./scripts/sync-hosts.sh --check <target-dir> [<target-dir> ...]
set -e
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
MODE="sync"
if [ "$1" = "--check" ]; then
  MODE="check"
  shift
fi
if [ "$#" -lt 1 ]; then
  echo "Usage: $0 [--check] <target-dir> [...]" >&2
  exit 2
fi

node "$ROOT/scripts/build.js" --check >/dev/null

FILES="mcphee.js mcphee.css vendor/typo/typo.min.js vendor/typo/en_US.aff vendor/typo/en_US.dic vendor/typo/en_US_2026.aff vendor/typo/en_US_2026.dic vendor/wordfreq/en-30k.txt vendor/wordfreq/en-bigrams.txt vendor/etymology/en-origins.txt"

FAILED=0
for DEST in "$@"; do
  if [ "$MODE" = "check" ]; then
    for F in $FILES; do
      if [ ! -f "$DEST/$F" ] || ! cmp -s "$ROOT/$F" "$DEST/$F"; then
        echo "DRIFT $DEST/$F"
        FAILED=1
      fi
    done
    if [ "$FAILED" -eq 0 ]; then
      echo "ok    $DEST matches mcphee $(node -e "console.log(require(process.argv[1]).version)" "$ROOT/package.json")"
    fi
  else
    mkdir -p "$DEST/vendor/typo" "$DEST/vendor/wordfreq" "$DEST/vendor/etymology"
    for F in $FILES; do
      cp "$ROOT/$F" "$DEST/$F"
    done
    if [ -f "$DEST/CHANGELOG.md" ]; then
      cp "$ROOT/CHANGELOG.md" "$DEST/CHANGELOG.md"
    fi
    echo "Synced $DEST"
  fi
done
exit "$FAILED"
