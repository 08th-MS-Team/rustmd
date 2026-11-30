#!/usr/bin/env bash
source "$(git rev-parse --show-toplevel)/tools/test-lib.sh"
need web/package.json "M1 で Web プロジェクトを追加後に利用可能"
cd "$ROOT/web"
BUILD=0; FILTER=()
for a in "$@"; do [ "$a" = --build ] && BUILD=1 || FILTER+=("$a"); done
h=$(sha1sum package-lock.json | cut -c1-40)
if [ ! -f node_modules/.lock-hash ] || [ "$(cat node_modules/.lock-hash)" != "$h" ]; then
  step web-install npm ci --no-audit --no-fund; echo "$h" > node_modules/.lock-hash
fi
step web-typecheck npx tsc --noEmit -p .
step web-lint npx eslint --max-warnings=0 src test
step web-test npx vitest run --reporter=dot "${FILTER[@]}"
grep -E 'Tests +[0-9]' "$LOGDIR/web-test.log" | tail -1
if [ $BUILD = 1 ]; then
  step web-build npm run build
  cur=$(du -sk dist | cut -f1); prev=$(cat "$LOGDIR/web-size.prev" 2>/dev/null || echo "$cur")
  echo "dist: ${cur}KB (前回 ${prev}KB)"; ls -S dist/*.js 2>/dev/null | head -5 | xargs -r du -k
  [ "$cur" -gt $((prev * 110 / 100)) ] && echo "WARN: バンドルサイズが 10% 以上増加"
  echo "$cur" > "$LOGDIR/web-size.prev"
  # Bundled npm packages changed? Keep the notices file in step (design doc 12.3).
  node tools/notices.mjs >/dev/null
  git -C "$ROOT" diff --quiet -- THIRD-PARTY-NOTICES.txt || echo "WARN: THIRD-PARTY-NOTICES.txt を更新した（コミットに含めること）"
fi
exit 0
