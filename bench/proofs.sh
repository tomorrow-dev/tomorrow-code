#!/usr/bin/env bash
# Rewrites docs/proofs.md, the public « Proofs » page, from what the guard measures:
#   - the compatibility suites for what Claude Code users bring (hooks, skills, plugins): tests run now;
#   - the performance baseline (bench/baseline/perf.json) and the targets it is checked against;
#   - the clean console of the web client (pnpm -C web/app e2e:errors, when pnpm is there);
#   - the parity matrix totals (docs/internal/parity-totals.sh).
# The nightly runs it after a green guard and publishes the page when it changed (release/nightly.sh).
#
#   bench/proofs.sh              run the suites and write docs/proofs.md
#   PROOFS_CONSOLE=skip          leave the console line « not run » (a host without a browser)
#   bench/proofs.sh --no-run     write the page from the baseline and the matrix only (suites shown as not run)
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2
run=true
[ "${1:-}" = "--no-run" ] && run=false
out="$root/docs/proofs.md"

# "N passed, M failed" summed over the `test result:` lines of a cargo test run.
suite() {
  local log
  log="$(nice cargo test -j "${PROOFS_JOBS:-4}" "$@" 2>&1)"
  awk '/^test result:/ { p += $4; f += $6 } END { printf "%d %d", p, f }' <<<"$log"
}

row() { # name passed failed
  local total=$(($2 + $3))
  if [ "$total" -eq 0 ]; then
    echo "| $1 | not run | |"
  else
    echo "| $1 | $2 / $total | $((100 * $2 / total)) % |"
  fi
}

hooks="0 0"
skills="0 0"
plugins="0 0"
if $run; then
  hooks="$(suite -p tmrw-hooks)"
  read -r hp hf <<<"$(suite -p tmrw --test hooks)"
  read -r a b <<<"$hooks"
  hooks="$((a + hp)) $((b + hf))"
  skills="$(suite -p tmrw-tools skill)"
  plugins="$(suite -p tmrw --test plugins)"
fi

console="not run"
if [ "${PROOFS_CONSOLE:-}" = skip ]; then
  console="not run (no browser on the guard host)"
elif $run && command -v pnpm >/dev/null 2>&1; then
  if flock /tmp/tmrw-bench.lock pnpm -C web/app e2e:errors >/dev/null 2>&1; then
    console="clean: no console message, exception, 4xx/5xx or lost request on any page"
  else
    console="dirty: the console guard failed, see \`pnpm -C web/app e2e:errors\`"
  fi
fi

perf="$(python3 - <<'PY'
import json
d = json.load(open("bench/baseline/perf.json"))
load = {p["turns"]: p["values"] for p in d["load"]}
print(f"| First input of `tmrw -p` | {d['first_input']['median_start_ms']:.1f} ms | 50 ms |")
print(f"| Private memory of a session at rest | {load[0]['idle_rss_kib_per_session'] / 1024:.2f} MiB | 10 MiB |")
top = max(load)
print(f"| Memory of a session at {top:,} turns | {load[top]['active_rss_kib_per_session'] / 1024:.2f} MiB | 25 MiB |")
print(f"| First response, 50 sessions at once (p95) | {load[0]['first_response_ms_p95']:.0f} ms | n/a |")
print(f"| Daemon, memory per background session | {d['daemon']['per_session_kib'] / 1024:.2f} MiB | 10 MiB |")
print(f"| Web client, JS payload | {d['web']['client_kib']:.0f} KiB | n/a |")
PY
)"
green_days="$("$root/release/guard-days.sh" 2>/dev/null || echo 0)"
commit="$(git -C "$root" rev-parse --short HEAD)"
totals="$(bash docs/internal/parity-totals.sh | awk '/^(fait|à faire|remplacé|hors périmètre) :/')"
done_lines="$(awk -F' : ' '$1 == "fait" { print $2 }' <<<"$totals")"
todo_lines="$(awk -F' : ' '$1 == "à faire" { print $2 }' <<<"$totals")"

cat >"$out" <<EOF
# Proofs

What Tomorrow Code claims, with the numbers behind it. This page is rewritten by the nightly guard
(\`bench/proofs.sh\`) after the full test suite is green, so it never describes a build that failed.
Measured on commit \`$commit\`.

## Compatibility with what you bring from Claude Code

The suites replay the protocol of Claude Code: real hook inputs recorded from Claude Code, skills (frontmatter,
arguments, plugin skills), and plugins (manifest, marketplace, install, hooks and skills shipped by a plugin).

| Corpus | Passing | Rate |
| --- | --- | --- |
$(row "Hooks" $hooks)
$(row "Skills" $skills)
$(row "Plugins" $plugins)

Line-by-line parity with Claude Code, Codex and the other harnesses: ${done_lines:-0} lines done,
${todo_lines:-0} to do (\`docs/internal/parity.md\`).

## Performance

Measured by \`bench/perf.sh\` on a fixed load (50 sessions, up to 10,000 turns of history). The guard fails when a
target is missed or when instructions retired, memory or allocations regress by more than 5 %.

| Measure | Now | Target |
| --- | --- | --- |
$perf

## Green guard

Days in a row the full guard (fmt, clippy, tests) has been green on \`main\`: $green_days
(\`docs/internal/guard-log.md\`, written by the nightly).

## Clean console

Every page of the web client runs against a fake daemon in headless Chrome, and the run fails on any console
message, exception, 4xx/5xx response or lost request.

Last run: $console.
EOF
echo "proofs: wrote $out"
