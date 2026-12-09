#!/usr/bin/env bash
# Prints the number of consecutive days the full guard has been green: the days between today and
# the first green pass that follows the last red one (0 when the last pass is red, or none is green).
# Reads docs/internal/guard-log.md, lines `- <UTC date>T<time>Z <commit> green|red`.
# Usage: release/guard-days.sh [log-file] [today as YYYY-MM-DD]
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
log="${1:-$root/docs/internal/guard-log.md}"
today="${2:-$(date -u +%F)}"
start=""
while read -r _ stamp _ result; do
  case "$result" in
    green) [ -n "$start" ] || start="${stamp%%T*}" ;;
    red) start="" ;;
  esac
done < <(grep -E '^- [0-9]{4}-[0-9]{2}-[0-9]{2}T[^ ]+ [^ ]+ (green|red)$' "$log" 2>/dev/null || true)
if [ -z "$start" ]; then
  echo 0
else
  echo $((($(date -ud "$today" +%s) - $(date -ud "$start" +%s)) / 86400))
fi
