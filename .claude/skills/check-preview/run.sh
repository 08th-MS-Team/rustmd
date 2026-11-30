#!/usr/bin/env bash
source "$(git rev-parse --show-toplevel)/tools/test-lib.sh"
need web/package.json "M1 で Web プロジェクトを追加後に利用可能"
cd "$ROOT/web"
if [ ! -f dist/index.html ] || [ -n "$(find src -newer dist/index.html -print -quit)" ]; then
  [ -d node_modules ] || step web-install npm ci --no-audit --no-fund
  step web-build npm run build
fi
cd "$ROOT"
node "$(dirname "$0")/run.cjs" "$@"
