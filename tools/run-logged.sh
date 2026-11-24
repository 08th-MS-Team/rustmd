#!/usr/bin/env bash
# Run a command, keep the full log under build/logs/, and print a short result.
#   usage: tools/run-logged.sh <name> <command> [args...]
# On success: one summary line. On failure: the last 60 lines of the log.
set -u
name="$1"; shift
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$root/build/logs"
log="$root/build/logs/$name.log"
start=$(date +%s)
"$@" >"$log" 2>&1
code=$?
elapsed=$(( $(date +%s) - start ))
if [ $code -eq 0 ]; then
  # cargo test prints one "test result:" line per target; add them up.
  summary=$(awk '/^test result:/ { p += $4; f += $6 } END { if (NR && (p || f)) printf "passed %d, failed %d", p, f }' "$log")
  echo "OK  $name (${elapsed}s) ${summary}  log: build/logs/$name.log"
else
  echo "FAIL $name (exit $code, ${elapsed}s)  log: build/logs/$name.log"
  tail -n 60 "$log"
fi
exit $code
