# Shared helpers for test skills. Source from run.sh.
set -uo pipefail
ROOT="$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)"
LOGDIR="$ROOT/build/logs"; mkdir -p "$LOGDIR"

# step <name> <cmd...> : run quietly, log to build/logs/<name>.log, print 1-line result.
step() {
  local name="$1"; shift
  local log="$LOGDIR/$name.log" t0=$SECONDS
  if "$@" >"$log" 2>&1; then
    echo "OK   $name ($((SECONDS-t0))s)"
  else
    local rc=$?
    echo "FAIL $name (exit $rc, $((SECONDS-t0))s) log: build/logs/$name.log"
    echo "----- tail -40 -----"; tail -40 "$log"; echo "--------------------"
    exit $rc
  fi
}

# need <path> <message> : exit 0 with a notice if a prerequisite is not yet present.
need() { [ -e "$ROOT/$1" ] || { echo "SKIP: $1 がまだ存在しません（$2）"; exit 0; }; }
