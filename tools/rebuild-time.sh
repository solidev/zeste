#!/usr/bin/env bash
# The debug rebuild time after a change to one file (`make rebuild-time`),
# best of three, two ways:
#
# - touched: the file's time changed, not its content. Cargo rebuilds its
#   crate and every crate after it; rustc's incremental cache reuses nearly
#   everything in the touched crate. Measured in the working tree.
# - edited: a private function appended, a new one each run, so the touched
#   crate's own share is real. Measured in a scratch git worktree of HEAD
#   (target/rebuild-time/worktree), removed after: the working tree is
#   never edited. Its build is kept in target/rebuild-time/target, for the
#   next measure.
#
# Each way: `cargo build -p sample` (the sample rebuilt), then
# `cargo build -p <crate> --lib` (the crate alone). Seconds, one line a file.
#
#   tools/rebuild-time.sh [touched|edited|both] [FILE…]
#
# FILE: paths from the workspace's root (default: the list below).
# CARGO_BUILD_JOBS is 4 unless set.

set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
CARGO="${CARGO:-cargo}"

mode="${1:-both}"
[ $# -gt 0 ] && shift
files=("$@")
if [ ${#files[@]} -eq 0 ]; then
  files=(
    sample/crates/network/network-api/src/lib.rs
    crates/zeste-api/src/openapi.rs
    crates/zeste-macros/src/model.rs
    crates/zeste-query/src/query.rs
    crates/zeste-db/src/postgres.rs
    crates/zeste-auth/src/lib.rs
  )
fi

# Seconds a command takes, its output dropped (a failure stops the script).
seconds() {
  local start end
  start=$(date +%s.%N)
  "$@" >/tmp/rebuild-time.$$.log 2>&1 || { echo "failed: $*" >&2; tail -30 /tmp/rebuild-time.$$.log >&2; exit 1; }
  end=$(date +%s.%N)
  echo "$end - $start" | bc
}

best() { printf '%s\n' "$@" | sort -n | head -n1; }

# The crate a file belongs to: its manifest's package name.
crate_of() {
  local dir
  dir=$(dirname "$1")
  while [ ! -f "$dir/Cargo.toml" ]; do dir=$(dirname "$dir"); done
  sed -n 's/^name = "\(.*\)"/\1/p' "$dir/Cargo.toml" | head -n1
}

# change FILE RUN: the change measured (touch, or a function appended).
change() {
  if [ "$mode_now" = touched ]; then
    touch "$1"
  else
    printf '\n#[allow(dead_code)]\nfn rebuild_time_probe_%s() -> &'"'"'static str {\n    "%s"\n}\n' "$2" "$2" >>"$1"
  fi
}

measure() {
  local f crate sample alone run
  for f in "${files[@]}"; do
    [ -f "$f" ] || { echo "$f: no such file" >&2; exit 1; }
    crate=$(crate_of "$f")
    sample=() alone=()
    $CARGO build -q -p sample >/dev/null 2>&1
    for run in 1 2 3; do
      change "$f" "s$run"
      sample+=("$(seconds $CARGO build -q -p sample)")
    done
    if [ "$crate" != sample ] && [[ "$f" != sample/* ]]; then
      $CARGO build -q -p "$crate" --lib >/dev/null 2>&1
      for run in 1 2 3; do
        change "$f" "c$run"
        alone+=("$(seconds $CARGO build -q -p "$crate" --lib)")
      done
      printf '%-8s %-50s sample %5.1f s   %s alone %5.1f s\n' "$mode_now" "$f" \
        "$(best "${sample[@]}")" "$crate" "$(best "${alone[@]}")"
    else
      printf '%-8s %-50s sample %5.1f s\n' "$mode_now" "$f" "$(best "${sample[@]}")"
    fi
  done
}

if [ "$mode" = touched ] || [ "$mode" = both ]; then
  mode_now=touched
  measure
fi
if [ "$mode" = edited ] || [ "$mode" = both ]; then
  mode_now=edited
  tree=target/rebuild-time/worktree
  git worktree remove --force "$tree" 2>/dev/null || true
  git worktree add -q --detach "$tree" HEAD
  trap 'cd "$OLDPWD"; git worktree remove --force "$tree"' EXIT
  export CARGO_TARGET_DIR="$PWD/target/rebuild-time/target"
  cd "$tree"
  measure
fi
