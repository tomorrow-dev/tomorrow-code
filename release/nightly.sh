#!/usr/bin/env bash
# The nightly: when origin/main has moved since the last release, runs the full guard on it (fmt,
# clippy, tests) and, when green, publishes it on the `latest` channel with release.sh. A red commit
# is not guarded twice. Run every 3 h by the user timer `tmrw-nightly` on the release machine.
# Usage: release/nightly.sh            one pass
#        release/nightly.sh --acceptance   one pass, then the real acceptance (bench/acceptance.sh on the
#                                      VPS; off by default, it spends model quota; it never blocks the release)
#        release/nightly.sh install    writes and starts the timer
# Environment: TMRW_GUARD_SSH   set (e.g. 'ssh root@100.124.123.77'): the guard and the `--features web` build run
#                               on that VPS, the binary is fetched and the real web bench runs here (no test that
#                               starts a daemon ever runs there). Unset: everything runs on this machine.
#              TMRW_GUARD_USER  the VPS user that owns the build (default sam)
#              TMRW_NIGHTLY_DRY=1  proof only: ignores `red`, writes no `red` nor guard log, skips the release and
#                               the proofs page; history lines end with « (dry) »
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="${TMRW_RELEASE_DIR:-$HOME/.cache/tmrw-release}"
state="${XDG_STATE_HOME:-$HOME/.local/state}/tmrw-release"
mkdir -p "$state"

# The test targets of crates/tmrw that start a real daemon: they never run on the VPS (the daemon of its user).
DAEMON_TESTS=(autopilot daemon delivery first_run incidents leftovers projects proof_capture restart terminal workflows)
guard_ssh="${TMRW_GUARD_SSH:-}"
guard_user="${TMRW_GUARD_USER:-sam}"
dry="${TMRW_NIGHTLY_DRY:-}"
sfx=; [ -n "$dry" ] && sfx=" (dry)"
vps_dir=/var/tmp/tmrw-nightly

acceptance=
[ "${1:-}" = --acceptance ] && acceptance=1
if [ "${1:-}" = install ]; then
  units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
  mkdir -p "$units"
  # release.sh builds the web client: the unit needs a lasting path to node and pnpm, not the
  # per-shell one of a version manager.
  node_version="$(node --version 2>/dev/null || true)"
  if ! printf '%s\n' "${node_version#v}" | awk -F. '{exit !($1 > 22 || ($1 == 22 && $2 >= 18))}'; then
    echo "nightly: Node >= 22.18 is required (found ${node_version:-none})" >&2; exit 1
  fi
  pnpm_bin="$(command -v pnpm)" || { echo "nightly: pnpm is required to build the web client" >&2; exit 1; }
  node_dir="$(dirname "$(readlink -f "$(command -v node)")")"
  pnpm_dir="$(dirname "$(readlink -f "$pnpm_bin")")"
  cat >"$units/tmrw-nightly.service" <<EOF
[Unit]
Description=tmrw nightly: full guard, then a signed release when green

[Service]
Type=oneshot
ExecStart=$root/release/nightly.sh
Environment=PATH=$HOME/.cargo/bin:$HOME/.local/bin:$node_dir:$pnpm_dir:/usr/local/bin:/usr/bin:/bin
Nice=19
IOSchedulingClass=idle
EOF
  cat >"$units/tmrw-nightly.timer" <<EOF
[Unit]
Description=tmrw nightly every 3 hours

[Timer]
OnCalendar=00/3:00
Persistent=true

[Install]
WantedBy=timers.target
EOF
  systemctl --user daemon-reload
  systemctl --user enable --now tmrw-nightly.timer
  systemctl --user list-timers tmrw-nightly.timer --no-pager
  exit 0
fi

git -C "$root" fetch -q origin
commit="$(git -C "$root" rev-parse origin/main)"
released="$(gh api 'repos/tomorrow-dev/tomorrow-code/releases?per_page=1' -q '.[0].target_commitish' 2>/dev/null || true)"
if [ "$commit" = "$released" ]; then
  echo "nightly: ${commit:0:8} is already released"
  exit 0
fi
if [ -z "$dry" ] && [ "$commit" = "$(cat "$state/red" 2>/dev/null || true)" ]; then
  echo "nightly: ${commit:0:8} was red, waiting for a new commit"
  exit 0
fi

if [ -e "$work/.git" ]; then
  git -C "$work" checkout -q --force --detach "$commit"
  git -C "$work" clean -qfd
else
  git -C "$root" worktree add -q --detach "$work" "$commit"
fi
if [ -z "$guard_ssh" ] && [ "$(du -s --block-size=1G "$work/target" 2>/dev/null | cut -f1)" -gt 20 ] 2>/dev/null; then
  cargo clean --manifest-path "$work/Cargo.toml"
fi

# Writes the result of this pass in docs/internal/guard-log.md (the count of green days comes from it) and
# publishes it; once the parity matrix has nothing left to do it leaves `b1-ready` (the green days) in the data
# folder, which the daemon turns into the inbox question « Prêt à passer à tmrw au quotidien ? ». A failure here never changes the result of the guard.
record_guard() {
  [ -n "$dry" ] && return 0
  local log=docs/internal/guard-log.md days data="${XDG_DATA_HOME:-$HOME/.local/share}/tmrw"
  echo "- $started ${commit:0:8} $1" >>"$log"
  days="$("$work/release/guard-days.sh" "$work/$log")"
  if ! bash docs/internal/parity-totals.sh | grep -q '^à faire :'; then
    mkdir -p "$data" && echo "$days" >"$data/b1-ready"
  fi
  git add "$log"
  git -c user.name=tmrw-nightly -c user.email=nightly@localhost commit -qm "docs: guard $1 on ${commit:0:8}" &&
    git fetch -q origin && git rebase -q origin/main && git push -q origin HEAD:main ||
    echo "nightly: the guard log was not published" >&2
}

# Waits for 5 GiB of free memory (checked every minute, an hour at most, else status 75 = postponed), then runs
# the command alone, capped, under the shared lock of the heavy jobs of this machine.
heavy() {
  local lock="${TMRW_HEAVY_LOCK:-/tmp/claude-1000/heavy.lock}" waited=0
  mkdir -p "$(dirname "$lock")"
  while [ "$(awk '/MemAvailable/ {print int($2 / 1048576)}' /proc/meminfo)" -lt 5 ]; do
    [ "$waited" -ge 60 ] && return 75
    sleep 60; waited=$((waited + 1))
  done
  flock "$lock" systemd-run --user --scope -q -p MemoryMax=5G -p MemorySwapMax=1G -p CPUQuota=800% nice -n 10 "$@"
}

# Runs one stage ("guard" or "web") of the VPS build: its sources at $commit under $vps_dir, a target of its own.
# The list of the daemon targets follows the stage name; the script is read by `bash -l` (fnm puts Node 22 on PATH).
remote_stage() {
  $guard_ssh "sudo -iu $guard_user bash -l -s -- $1 $commit ${DAEMON_TESTS[*]}" <<'REMOTE'
set -euo pipefail
stage=$1 commit=$2; shift 2
dir=/var/tmp/tmrw-nightly src=/var/tmp/tmrw-nightly/src
mkdir -p "$dir"
[ -d "$src/.git" ] || git clone -q https://github.com/tomorrow-dev/tomorrow-code.git "$src"
cd "$src"
git fetch -q origin
git checkout -q --force --detach "$commit"
git clean -qfd
export RUSTC_WRAPPER= CARGO_TARGET_DIR="$dir/target" CARGO_BUILD_JOBS=3
case $stage in
guard)
  safe=()
  for f in crates/tmrw/tests/*.rs; do
    n=$(basename "$f" .rs)
    case " $* " in *" $n "*) ;; *) safe+=(--test "$n") ;; esac
  done
  nice -n 15 cargo fmt --all --check
  nice -n 15 cargo clippy --workspace --all-targets -- -D warnings
  nice -n 15 cargo test --workspace --exclude tmrw --no-fail-fast -- --test-threads=2
  nice -n 15 cargo test -p tmrw --lib --bins --no-fail-fast -- --test-threads=2
  nice -n 15 cargo test -p tmrw --features web "${safe[@]}" --no-fail-fast -- --test-threads=2
  nice -n 15 cargo test --workspace --doc -- --test-threads=2
  ;;
web)
  pnpm -C web/app install --frozen-lockfile
  pnpm -C web/app build
  nice -n 15 cargo build -p tmrw --features web
  ;;
esac
REMOTE
}

remote_guard() { remote_stage guard >"$state/guard.log" 2>&1; }
remote_web_build() { remote_stage web >"$state/real.log" 2>&1; }

# Brings the debug binary of the VPS here; refuses one that needs a newer glibc than this machine has.
fetch_binary() {
  local bin="$state/real/tmrw" need have
  mkdir -p "$state/real"
  scp -q "${guard_ssh#* }:$vps_dir/target/debug/tmrw" "$bin" || return 1
  need="$(objdump -T "$bin" | grep -oE 'GLIBC_2\.[0-9]+' | sort -Vu | tail -1)"
  have="$(ldd --version | sed -n '1s/.* //p')"
  if [ -n "$need" ] && [ "$(printf '%s\n%s\n' "${need#GLIBC_}" "$have" | sort -V | tail -1)" != "$have" ]; then
    echo "nightly: the VPS binary needs $need, this machine has glibc $have" >&2
    return 1
  fi
}

# The web against the real daemon, here, with the binary of the VPS (the front is embedded at its build).
local_real() { (cd "$work/web/app" && heavy node e2e/real.ts --tmrw "$state/real/tmrw") ; }

# The real web guard: a debug build with the front and a scripted model. Remote mode builds on the VPS and runs here.
real_web_guard() {
  if [ -n "$guard_ssh" ]; then
    { remote_web_build && fetch_binary && local_real; } >>"$state/real.log" 2>&1
  else
    (cd "$work" && pnpm -C web/app build >/dev/null && cargo build -j 6 -p tmrw --features web &&
      cd web/app && TMRW_BIN="$work/target/debug/tmrw" flock /tmp/tmrw-bench.lock pnpm e2e:real) >"$state/real.log" 2>&1
  fi
}

# The fmt, clippy and tests guard, on the VPS or here.
run_guard() {
  if [ -n "$guard_ssh" ]; then
    remote_guard
  else
    cargo fmt --all --check >"$state/guard.log" 2>&1 &&
      cargo clippy -j 6 --workspace --all-targets -- -D warnings >>"$state/guard.log" 2>&1 &&
      cargo test -j 6 --workspace --no-fail-fast -- --test-threads=4 >>"$state/guard.log" 2>&1
  fi
}

cd "$work"
started="$(date -u +%FT%TZ)"
if run_guard; then
  echo "$started ${commit:0:8} green$sfx" >>"$state/history"
  record_guard green
  # The autonomy dogfood (no network, no model): optional, it never blocks the release.
  if [ -z "$dry" ] && [ -x "$work/target/debug/tmrw" ]; then
    if TIMEOUT=300 "$work/bench/autonomy-dogfood.sh" "$work/target/debug/tmrw" >"$state/dogfood.log" 2>&1; then
      echo "$started ${commit:0:8} autonomy dogfood green" >>"$state/history"
    else
      echo "$started ${commit:0:8} autonomy dogfood red, see $state/dogfood.log" >>"$state/history"
    fi
  fi
  if [ -z "$dry" ] && [ -n "$acceptance" ]; then
    if "$work/bench/acceptance.sh" >"$state/acceptance.log" 2>&1; then
      echo "$started ${commit:0:8} real acceptance green" >>"$state/history"
    else
      echo "$started ${commit:0:8} real acceptance red, see $state/acceptance.log" >>"$state/history"
    fi
  fi
  # The web finish guard (cut words, overlaps, contrast, raw keys): optional while its sev-3 findings are being
  # cleared, it never blocks the release. Once `--fail 3` stays green for three passes, drop `|| true` to block.
  if [ -d "$work/web/app" ] && command -v pnpm >/dev/null; then
    if [ -n "$dry" ]; then :
    elif (cd "$work/web/app" && pnpm install --frozen-lockfile >/dev/null 2>&1 &&
      flock /tmp/tmrw-bench.lock pnpm e2e:polish --out "$state/polish") >"$state/polish.log" 2>&1; then
      echo "$started ${commit:0:8} polish guard green" >>"$state/history"
    else
      echo "$started ${commit:0:8} polish guard red, see $state/polish.log" >>"$state/history"
    fi
    # The screenshot guard: the main pages against the committed base (e2e/shots-baseline); the diffs stay in
    # web/app/shots-diff of this checkout ($work/web/app/shots-diff). It never blocks the release: a wanted change is taken with `pnpm shots:update`.
    if [ -n "$dry" ]; then :
    elif (cd "$work/web/app" && flock /tmp/tmrw-bench.lock pnpm shots:check) >"$state/shots.log" 2>&1; then
      echo "$started ${commit:0:8} shots guard green" >>"$state/history"
    else
      echo "$started ${commit:0:8} shots guard red, see $state/shots.log" >>"$state/history"
    fi
    # The web against the real daemon (e2e/real.ts: a session opened, its stream, a network cut and the
    # catch-up, the scroll, a change of model; every page): a debug build with the front, a scripted model.
    real_status=0
    real_web_guard || real_status=$?
    case $real_status in
      0) echo "$started ${commit:0:8} real web guard green$sfx" >>"$state/history" ;;
      75) echo "$started ${commit:0:8} real web guard postponed$sfx (memory)" >>"$state/history" ;;
      *) echo "$started ${commit:0:8} real web guard red$sfx, see $state/real.log" >>"$state/history" ;;
    esac
  fi
  [ -n "$dry" ] && exit 0
  "$root/release/release.sh" "$commit"
  # The Proofs page of the README is rewritten from this green run; a failure here never undoes the release.
  if "$work/bench/proofs.sh" >>"$state/guard.log" 2>&1 && ! git diff --quiet -- docs/proofs.md; then
    git add docs/proofs.md
    git -c user.name=tmrw-nightly -c user.email=nightly@localhost commit -qm "docs: proofs page rewritten by the nightly guard on ${commit:0:8}" &&
      git fetch -q origin && git rebase -q origin/main && git push -q origin HEAD:main ||
      echo "nightly: the proofs page was not published" >&2
  fi
else
  [ -z "$dry" ] && echo "$commit" >"$state/red"
  echo "$started ${commit:0:8} red$sfx, see $state/guard.log" >>"$state/history"
  record_guard red || true
  echo "nightly: the guard is red on ${commit:0:8}, see $state/guard.log" >&2
  exit 1
fi
