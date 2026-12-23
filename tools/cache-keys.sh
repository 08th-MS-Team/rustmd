#!/usr/bin/env bash
# Cache keys for CI (.github/workflows), as `name=hash` lines for $GITHUB_OUTPUT.
#   bash tools/cache-keys.sh cargo|npm ...
# The lock files also hold the version of rustmd itself. It is left out, so that raising the version (every
# release) does not start a second, identical set of caches.
set -euo pipefail
cd "$(dirname "$0")/.."

hash() { sha256sum | cut -c1-20; }

for name in "$@"; do
  case "$name" in
    cargo)
      # The compiler too: `target` built by another rustc is rebuilt from scratch and would never be replaced.
      key=$({ rustc --version; tr -d '\r' < Cargo.lock | sed -E '/^name = "rustmd(-core)?"$/{n;d;}'; } | hash)
      ;;
    npm)
      key=$(node -e '
        const lock = JSON.parse(require("fs").readFileSync("web/package-lock.json", "utf8"));
        delete lock.version;
        delete lock.packages[""].version;
        process.stdout.write(JSON.stringify(lock));' | hash)
      ;;
    *)
      echo "unknown key: $name" >&2
      exit 1
      ;;
  esac
  echo "$name=$key"
done
