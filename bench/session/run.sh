#!/usr/bin/env bash
# One session, tmrw against Claude Code, on the tasks of tasks.psv (docs/internal/perf/session-2026-12-12.md).
# Each run works in a throwaway worktree of HEAD under $OUT, never in the live checkout.
#   bench/session/run.sh <out-dir> [tool ...] [-- task ...]   tools: tmrw claude (default both)
# Env: TMRW (binary, default target/debug/tmrw), MODEL (default claude-sonnet-5-5), PASS (label, default 1).
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"; shift
tools=(); only=()
while [ $# -gt 0 ]; do [ "$1" = -- ] && { shift; only=("$@"); break; }; tools+=("$1"); shift; done
[ ${#tools[@]} -gt 0 ] || tools=(tmrw claude)
tmrw="${TMRW:-$root/target/debug/tmrw}"; model="${MODEL:-claude-sonnet-5-5}"; pass="${PASS:-1}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
grep -v '^#' "$here/tasks.psv" | while IFS='|' read -r id kind verify prompt; do
  [ ${#only[@]} -eq 0 ] || [[ " ${only[*]} " == *" $id "* ]] || continue
  for tool in "${tools[@]}"; do
    run="$out/$tool-$id-$pass"; copy="$run/copy"
    rm -rf "$run"; mkdir -p "$run"
    git -C "$root" worktree add -q --detach "$copy" HEAD
    case "$tool" in
      tmrw) cmd=("$tmrw" -p --model "$model" --dangerously-skip-permissions --output-format stream-json --verbose --include-partial-messages) ;;
      claude) cmd=(claude -p --model "$model" --dangerously-skip-permissions --output-format stream-json --verbose --include-partial-messages) ;;
    esac
    echo "== $tool $id"
    (cd "$copy" && "${cmd[@]}" "$prompt" </dev/null 2>"$run/stderr" | python3 -I "$here/stamp.py" >"$run/stream.jsonl")
    echo "exit=$?" >"$run/status"
    if [ -n "$verify" ]; then (cd "$copy" && bash -c "$verify" >"$run/verify.log" 2>&1); echo "verify=$?" >>"$run/status"; fi
    git -C "$copy" diff --stat >"$run/diff.stat"; git -C "$copy" status --short >>"$run/diff.stat"
    git -C "$root" worktree remove --force "$copy"
  done
done
python3 -I "$here/report.py" "$out"
