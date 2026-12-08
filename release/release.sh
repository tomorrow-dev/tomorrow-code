#!/usr/bin/env bash
# Builds the static (musl) binaries of a commit for x86_64 and aarch64, signs them with minisign and
# publishes a GitHub release. The build runs in its own worktree, so the working copy stays untouched and
# the release is exactly the commit. The version comes from release/version.sh, the last release plus
# 0.0.1: a nightly stamps it in the worktree only; a stable commits Cargo.toml, Cargo.lock and its
# CHANGELOG.md section on main, pushes it and releases that commit.
# Usage: release/release.sh [--stable] [<rev>]   (default rev: origin/main; without --stable, a nightly,
# prerelease on the `latest` channel)
# Needs cargo-zigbuild and zig (cross builds) and minisign. The key is ~/.minisign/tmrw.key (MINISIGN_KEY),
# its public half crates/tmrw/minisign.pub; create the pair once with
#   minisign -G -W -p crates/tmrw/minisign.pub -s ~/.minisign/tmrw.key
set -euo pipefail
mark=(--prerelease)
stable=false
rev=origin/main
for arg in "$@"; do
  case "$arg" in
    --stable) mark=(--latest) stable=true ;;
    *) rev="$arg" ;;
  esac
done
key="${MINISIGN_KEY:-$HOME/.minisign/tmrw.key}"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="${TMRW_RELEASE_DIR:-$HOME/.cache/tmrw-release}"

git -C "$root" fetch -q --tags origin
version="$("$root/release/version.sh" next "$rev")"
if $stable; then
  # The short « Nouveautés » / « What's new » of `## Unreleased` go to the new section (decision of
  # 2026-12-08); a stable without them does not ship, a nightly never needs them.
  news="$(git -C "$root" show "$rev:CHANGELOG.md" | awk '
    /^## / { in_unreleased = ($0 ~ /^## Unreleased/); show = 0 }
    in_unreleased && /^#### / { show = ($0 == "#### Nouveautés" || $0 == "#### What'"'"'s new") }
    in_unreleased && show { print }')"
  for heading in "#### Nouveautés" "#### What's new"; do
    if ! grep -qxF "$heading" <<<"$news" || ! grep -A20 -xF "$heading" <<<"$news" | grep -q '^- '; then
      echo "error: CHANGELOG.md has no \"$heading\" section with lines under ## Unreleased on $rev; write the news of $version first" >&2
      exit 1
    fi
  done
  notes="$("$root/release/version.sh" changelog "$rev")"
  notes="$(NEWS="$news" awk 'NR == 1 { print; print ""; print ENVIRON["NEWS"]; next } { print }' <<<"$notes")"
else
  notes="tmrw $version"
fi
if [ -e "$work/.git" ]; then
  git -C "$work" checkout -q --force --detach "$rev"
  git -C "$work" clean -qfd
else
  git -C "$root" worktree add -q --detach "$work" "$rev"
fi
cd "$work"
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
if $stable; then
  cargo update -q --workspace --offline
  section="$(mktemp)"
  printf '%s\n\n' "$notes" >"$section"
  # The new section goes before the previous release's, after `## Unreleased`.
  awk -v file="$section" 'seen && /^## / && !done { while ((getline line < file) > 0) print line; done = 1 }
    /^## Unreleased/ { seen = 1 } { print } END { if (!done) { print ""; while ((getline line < file) > 0) print line } }' \
    CHANGELOG.md >"$section.md"
  mv "$section.md" CHANGELOG.md
  rm -f "$section"
  # What moved to the new section leaves `## Unreleased`.
  awk '/^## / { in_unreleased = ($0 ~ /^## Unreleased/); skip = 0 }
    in_unreleased && /^#### / { skip = ($0 == "#### Nouveautés" || $0 == "#### What'"'"'s new") }
    !skip { print }' CHANGELOG.md >CHANGELOG.tmp
  mv CHANGELOG.tmp CHANGELOG.md
  git add Cargo.toml Cargo.lock CHANGELOG.md
  git commit -q -m "chore(release): v$version"
  git push -q origin HEAD:main
fi
commit="$(git rev-parse HEAD)"
export TMRW_VERSION="$version"

out="$work/target/release-assets"
rm -rf "$out"
mkdir -p "$out"
assets=()
# The released binary embeds the web client: built once, then the `web` feature takes it in.
nice -n 19 pnpm -C web/app install --frozen-lockfile
nice -n 19 pnpm -C web/app build
for arch in x86_64 aarch64; do
  target="$arch-unknown-linux-musl"
  nice -n 19 cargo zigbuild -j 6 --profile dist --target "$target" -p tmrw --features web
  name="tmrw-$target"
  cp "target/$target/dist/tmrw" "$out/$name"
  minisign -S -s "$key" -m "$out/$name" -x "$out/$name.minisig" -t "tmrw $version $target $commit"
  assets+=("$out/$name" "$out/$name.minisig")
done
$stable || git checkout -q -- Cargo.toml Cargo.lock

gh release create "v$version" "${assets[@]}" --repo tomorrow-dev/tomorrow-code --target "$commit" \
  --title "tmrw $version" --notes "$notes ($commit)" "${mark[@]}"
