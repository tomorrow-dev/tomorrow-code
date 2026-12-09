#!/usr/bin/env bash
# The chain of a streamed answer, measured stage by stage, with and without what a VPS puts in front
# of the daemon. No network, no real model: an isolated daemon (HOME and XDG in a folder of its own
# under /var/tmp, free ports), a Chat Completions server that streams 200 words 25 ms apart
# (bench/stream-mock.py), and a proxy (bench/stream-proxy.mjs, Node) that adds latency, buffering,
# compression or a bandwidth limit. For each scenario `tmrw doctor stream <url>` reads the stream the
# way a browser does, and `tmrw doctor stream <file>` tells what each stage of the chain saw:
#   provider (body of the model) -> core -> heard (daemon) -> flush (after the 50 ms hold) ->
#   write (frame sent) -> client (read at the other end).
#
#   bench/stream.sh [path/to/tmrw]     (default: target/debug/tmrw of this checkout)
#   SCENARIOS="direct latency200 ..." picks the scenarios; KEEP=1 keeps the working folder.
# A scenario is one of: direct, latency100, latency300, buffered, gzip, brotli, slow (see `proxy_args`).
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tmrw="$(readlink -f "${1:-${CARGO_TARGET_DIR:-$root/target}/debug/tmrw}")"
[ -x "$tmrw" ] || { echo "no binary: $tmrw" >&2; exit 2; }
scenarios="${SCENARIOS:-direct latency100 latency300 buffered gzip brotli slow}"
watch_seconds=22
D="$(mktemp -d "${STREAM_BASE:-/var/tmp}/tmrw-stream.XXXXXX")"
pids=()
cleanup() {
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
  if [ -n "${KEEP:-}" ]; then echo "kept: $D"; else rm -rf "$D"; fi
}
trap cleanup EXIT

free_port() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
wait_for() { # seconds, command...
  local until=$((SECONDS + $1))
  shift
  while ! "$@" >/dev/null 2>&1; do
    [ "$SECONDS" -lt "$until" ] || return 1
    sleep 1
  done
}
proxy_args() { # scenario -> the options of the proxy; empty for direct
  case "$1" in
    direct) ;;
    latency100) echo "--latency 100" ;;
    latency300) echo "--latency 300" ;;
    buffered) echo "--latency 100 --buffer 8192 --flush 4000" ;;
    gzip) echo "--latency 100 --gzip" ;;
    brotli) echo "--latency 100 --brotli" ;;
    slow) echo "--latency 200 --kbps 256" ;;
    *) echo "unknown scenario: $1" >&2; return 1 ;;
  esac
}

export HOME="$D/home" XDG_CONFIG_HOME="$D/home/config" XDG_DATA_HOME="$D/home/data" \
  XDG_STATE_HOME="$D/home/state" XDG_CACHE_HOME="$D/home/cache" XDG_RUNTIME_DIR="$D/run"
mkdir -p "$HOME" "$XDG_CONFIG_HOME/tmrw" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
for name in $(env | cut -d= -f1 | grep -E '^(CLAUDE|CODEX|OPENCODE|AI_AGENT|ANTHROPIC|OPENAI|GEMINI)'); do unset "$name"; done
unset TMRW_JOB_ID TMRW_TOKEN
git config --global user.name stream
git config --global user.email stream@example.test
git config --global init.defaultBranch main

python3 "$root/bench/stream-mock.py" "$D/model.port" 200 25 8000 &
pids+=("$!")
wait_for 10 test -s "$D/model.port" || { echo "the scripted model does not start" >&2; exit 1; }

web_port="$(free_port)"
cat >"$XDG_CONFIG_HOME/tmrw/tmrw.jsonc" <<EOF
{
  "executorModel": "mock/m",
  "strongModel": "mock/m",
  "endpoints": { "mock": { "base_url": "http://127.0.0.1:$(cat "$D/model.port")/v1", "local": true, "models": ["m"] } },
  "web": { "port": $web_port }
}
EOF
git init -q "$D/proj"
cd "$D/proj" || exit 1
printf '# demo\n' >README.md
git add -A && git commit -qm demo

# The folder is trusted, in the throwaway home, as Claude Code's file says it: no screen to answer.
printf '{"projects": {"%s": {"hasTrustDialogAccepted": true}}}\n' "$D/proj" >"$HOME/.claude.json"

export TMRW_STREAM_PROBE="$D/probe"
"$tmrw" daemon run >"$D/daemon.out" 2>&1 &
pids+=("$!")
wait_for 30 "$tmrw" daemon status || { echo "the daemon does not answer" >&2; cat "$D/daemon.out" >&2; exit 1; }
"$tmrw" project add >/dev/null 2>&1

export TMRW_WEB_TOKEN="$("$tmrw" web pair --token stream 2>/dev/null)"
newest_session() {
  curl -s -H "authorization: Bearer $TMRW_WEB_TOKEN" "http://127.0.0.1:$web_port/api/snapshot" | python3 -c '
import json, sys
sessions = json.load(sys.stdin).get("sessions", [])
print(sessions[0]["id"] if sessions else "")'
}

for scenario in $scenarios; do
  args="$(proxy_args "$scenario")" || exit 2
  port="$web_port"
  if [ -n "$args" ] || [ "$scenario" != direct ]; then
    port="$(free_port)"
    # shellcheck disable=SC2086
    node "$root/bench/stream-proxy.mjs" "$port" "$web_port" $args &
    pids+=("$!")
    sleep 1
  fi
  before="$(newest_session)"
  start=$(($(date +%s%N) / 1000))
  "$tmrw" --bg --model mock/m "Say something long" >/dev/null 2>&1
  id=""
  for _ in $(seq 1 20); do
    id="$(newest_session)"
    [ -n "$id" ] && [ "$id" != "$before" ] && break
    sleep 0.3
  done
  [ -n "$id" ] || { echo "== $scenario: no session started" >&2; continue; }
  echo "== $scenario ${args:+(proxy $args)}"
  "$tmrw" doctor stream "http://127.0.0.1:$port/api/session/events?id=$id&since=0" "$watch_seconds"
  end=$(($(date +%s%N) / 1000))
  awk -v a="$start" -v b="$end" '$1 >= a && $1 <= b' "$D/probe" >"$D/probe.$scenario"
  "$tmrw" doctor stream "$D/probe.$scenario"
  echo
  # The proxy of this scenario goes; the next one starts its own.
  [ "$port" != "$web_port" ] && kill "${pids[-1]}" 2>/dev/null
  sleep 20 # the answer of this scenario ends before the next one starts
done
