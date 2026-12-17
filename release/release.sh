#!/usr/bin/env bash
# Builds the static (musl) binaries of a commit for x86_64 and aarch64, signs them with minisign and
# publishes a GitHub release. The build runs in its own worktree, so the working copy stays untouched and
# the release is exactly the commit. The version comes from release/version.sh, the last release plus
# 0.0.1: a nightly stamps it in the worktree only; a stable commits Cargo.toml, Cargo.lock and its
# CHANGELOG.md section on main, pushes it and releases that commit.
# Usage: release/release.sh [--stable] [<rev>]   (default rev: origin/main; without --stable, a nightly,
# prerelease on the `latest` channel)
# With TMRW_BUILD_SSH (for example `ssh root@host`) and TMRW_BUILD_USER, the two musl builds run on that host
# (rsync of the worktree, `pnpm install` and the web client build there, `su - $TMRW_BUILD_USER -c cargo zigbuild`, binaries copied back) and the
# signing and the GitHub release stay here; TMRW_RELEASE_TARGETS (default `x86_64 aarch64`) narrows the targets.
# The targets build in one cargo run at full parallelism, or one after the other when the build host has under 24 GiB
# of memory (the two final rustc of the dist profile need about 2.5 + 5 GB); TMRW_RELEASE_SERIAL=1|0 forces the choice.
# TMRW_RELEASE_NICE=1 lowers the parallelism to nice -n 19 -j 6. The git
# dependencies (tomorrow-source) are fetched here and copied to the build host, which has no access to them.
# A stable interrupted after its version commit reached main resumes from that commit when rerun, even once main moved on.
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
# One release at a time on a machine: the nightly timer, a manual run and a remote build share ~/.cache/tmrw-release.
exec 8>"${TMPDIR:-/tmp}/tmrw-release.lock"
if ! flock -n 8; then
  echo "error: another release is running on this machine (lock ${TMPDIR:-/tmp}/tmrw-release.lock); wait for it or stop it first" >&2
  exit 1
fi
root="$(cd "$(dirname "$0")/.." && pwd)"
work="${TMRW_RELEASE_DIR:-$HOME/.cache/tmrw-release}"

git -C "$root" fetch -q --tags origin
version="$("$root/release/version.sh" next "$rev")"
resume=false
version_commit=""
$stable && version_commit="$(git -C "$root" log -1 --format=%H --grep="^chore(release): v${version//./\\.}\$" "$rev")"
if [ -n "$version_commit" ]; then
  rev="$version_commit"
  resume=true
  notes="$(git -C "$root" show "$rev:CHANGELOG.md" | awk -v h="## $version " 'index($0, h) == 1 { on = 1 } on && /^## / && index($0, h) != 1 { exit } on { print }')"
  echo "resuming the stable v$version from its version commit $(git -C "$root" rev-parse --short "$rev")" >&2
elif $stable; then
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
$resume || sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
if $stable && ! $resume; then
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
slow=()
jobs=()
if [ "${TMRW_RELEASE_NICE:-0}" = 1 ]; then
  slow=(nice -n 19)
  jobs=(-j 6)
fi
remote_ssh="${TMRW_BUILD_SSH:-}"
remote_user="${TMRW_BUILD_USER:-sam}"
if [ -z "$remote_ssh" ]; then
  "${slow[@]}" pnpm -C web/app install --frozen-lockfile
  "${slow[@]}" pnpm -C web/app build
fi
meminfo_gib="awk '/^MemTotal/ {print int(\$2/1048576)}' /proc/meminfo"
if [ -n "$remote_ssh" ]; then
  host_dir="/home/$remote_user/build/src"
  $remote_ssh "mkdir -p $host_dir && chown -R $remote_user:$remote_user /home/$remote_user/build"
  rsync -a --delete -e "${remote_ssh%% *}" --exclude .git --exclude target --exclude node_modules \
    --exclude web/app/.e2e-build "$work/" "${remote_ssh#* }:$host_dir/"
  # The host cannot clone the private git dependencies: fetched here, their git cache goes with the sources.
  cargo fetch -q --locked
  cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  $remote_ssh "mkdir -p /home/$remote_user/.cargo/git"
  rsync -a -e "${remote_ssh%% *}" "$cargo_home/git/db" "$cargo_home/git/checkouts" \
    "${remote_ssh#* }:/home/$remote_user/.cargo/git/"
  $remote_ssh "chown -R $remote_user:$remote_user /home/$remote_user/build /home/$remote_user/.cargo/git"
  # The web client is built on the host, after the sync: nothing heavy runs on this machine.
  $remote_ssh "su - $remote_user -c 'cd build/src && pnpm -C web/app install --frozen-lockfile && pnpm -C web/app build'"
  build_mem_gib="$($remote_ssh "$meminfo_gib")"
else
  build_mem_gib="$(eval "$meminfo_gib")"
fi

# build TARGET...: one cargo run for the given targets, on the build host.
build() {
  local flags=()
  local t
  for t in "$@"; do flags+=(--target "$t-unknown-linux-musl"); done
  if [ -n "$remote_ssh" ]; then
    $remote_ssh "su - $remote_user -c '. ~/.cargo/env; export PATH=\$HOME/.local/bin:\$PATH RUSTC_WRAPPER= TMRW_VERSION=$version TMRW_COMMIT=${commit:0:8}; cd build/src && cargo zigbuild --locked ${jobs[*]} --profile dist ${flags[*]} -p tmrw --features web'"
  else
    "${slow[@]}" cargo zigbuild --locked "${jobs[@]}" --profile dist "${flags[@]}" -p tmrw --features web
  fi
}

read -ra targets_list <<<"${TMRW_RELEASE_TARGETS:-x86_64 aarch64}"
serial="${TMRW_RELEASE_SERIAL:-}"
if [ -z "$serial" ]; then
  if [ "$build_mem_gib" -lt 24 ]; then serial=1; else serial=0; fi
fi
if [ "$serial" = 1 ]; then
  echo "building ${targets_list[*]} in series ($build_mem_gib GiB < 24 GiB or forced)" >&2
  for t in "${targets_list[@]}"; do build "$t"; done
else
  echo "building ${targets_list[*]} in one cargo run ($build_mem_gib GiB)" >&2
  build "${targets_list[@]}"
fi
for arch in ${TMRW_RELEASE_TARGETS:-x86_64 aarch64}; do
  target="$arch-unknown-linux-musl"
  name="tmrw-$target"
  if [ -n "$remote_ssh" ]; then
    scp -q "${remote_ssh#* }:$host_dir/target/$target/dist/tmrw" "$out/$name"
  else
    cp "target/$target/dist/tmrw" "$out/$name"
  fi
  minisign -S -s "$key" -m "$out/$name" -x "$out/$name.minisig" -t "tmrw $version $target $commit"
  assets+=("$out/$name" "$out/$name.minisig")
done
$stable || git checkout -q -- Cargo.toml Cargo.lock

gh release create "v$version" "${assets[@]}" --repo tomorrow-dev/tomorrow-code --target "$commit" \
  --title "tmrw $version" --notes "$notes ($commit)" "${mark[@]}"
