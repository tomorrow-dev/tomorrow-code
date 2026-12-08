#!/usr/bin/env bash
# Computes the versions of tmrw from git (decision « Versions automatiques », 2026-12-06). Read only.
# Usage: release/version.sh next [<rev>]        the next version X.Y.Z
#        release/version.sh changelog [<rev>]   the CHANGELOG.md section of the next stable
#        release/version.sh dev                 X.Y.Z-dev+<sha>[.dirty] of the working copy
# Every release, nightly or stable, is the last released X.Y.Z plus 0.0.1 (decision of 2026-12-08); the
# stable is only marked `--latest`. Without any release tag, the version of Cargo.toml is the first one.
# The changelog covers the commits since the last stable, the last version with a section in CHANGELOG.md.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cmd="${1:?usage: version.sh next|changelog|dev [<rev>]}"
rev="${2:-HEAD}"

last_release() {
  git -C "$root" tag --list 'v*' | { grep -E '^v[0-9]+\.[0-9]+\.[0-9]+(-nightly\.[0-9]+)?$' || true; } \
    | sed 's/-nightly\..*//' | sort -V | tail -n 1
}

last_stable() {
  git -C "$root" show "$rev:CHANGELOG.md" 2>/dev/null | sed -n 's/^## \([0-9][0-9.]*\) .*/v\1/p' | head -n 1
}

subjects() {
  local tag
  tag="$(last_stable)"
  if [ -n "$tag" ] && git -C "$root" rev-parse -q --verify "$tag^{commit}" >/dev/null; then
    git -C "$root" log --format='%s%x1f%b%x1e' "$tag..$rev"
  else
    git -C "$root" log --format='%s%x1f%b%x1e' "$rev"
  fi
}

next() {
  local tag
  tag="$(last_release)"
  if [ -z "$tag" ]; then
    git -C "$root" show "$rev:Cargo.toml" | sed -n 's/^version = "\(.*\)"/\1/p' | head -n 1
    return
  fi
  local major minor patch
  IFS=. read -r major minor patch <<<"${tag#v}"
  echo "$major.$minor.$((patch + 1))"
}

case "$cmd" in
  next) next ;;
  changelog)
    subjects | awk -v version="$(next)" -v date="$(date -u +%F)" 'BEGIN { RS = "\x1e"; FS = "\x1f" }
      { sub(/^\n+/, "", $1) }
      $1 == "" { next }
      $1 ~ /^feat(\([^)]*\))?!?:/ { features = features "- " $1 "\n"; next }
      $1 ~ /^fix(\([^)]*\))?!?:/ { fixes = fixes "- " $1 "\n"; next }
      $1 ~ /^(docs|chore|test|style)(\([^)]*\))?!?:/ { next }
      { other = other "- " $1 "\n" }
      END {
        printf "## %s (%s)\n", version, date
        if (features != "") printf "\n### Features\n\n%s", features
        if (fixes != "") printf "\n### Fixes\n\n%s", fixes
        if (other != "") printf "\n### Other\n\n%s", other
      }'
    ;;
  dev)
    sha="$(git -C "$root" rev-parse --short HEAD)"
    dirty=""
    git -C "$root" diff --quiet HEAD -- 2>/dev/null || dirty=".dirty"
    echo "$(next)-dev+$sha$dirty"
    ;;
  *)
    echo "usage: version.sh next|changelog|dev [<rev>]" >&2
    exit 2
    ;;
esac
