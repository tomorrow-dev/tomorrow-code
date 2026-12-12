#!/usr/bin/env bash
# The real end-to-end acceptance: a host with tmrw installed and a model login, a throwaway project
# (`acceptance-<time>`), the whole user path through the daemon API and the CLI, then the observable
# result. No fixture, no mock: what the person sees on the real machine.
#
#   bench/acceptance.sh [options] [<ssh host>]
#     <ssh host>       default root@100.124.123.77 (then `su - sam`, XDG_RUNTIME_DIR=/run/user/1000);
#                      `local` runs on this machine, `user@host` runs as that user without su
#     --budget USD     cost ceiling of the run in dollars of list price (default 1); the pilot is
#                      cut and the run fails when the sessions of the project cost more
#     --timeout SEC    how long the pilot may take on the one item (default 900)
#     --model NAME     cheap model of the throwaway project (default claude-haiku-4-5)
#     --keep           do not clean up (to look at what is left)
#
# The steps: project new (local; a remote only with ACCEPTANCE_GITHUB=1 on a deletable test account) -> initial commit and git identity ->
# goal sentence -> items -> level of autonomy -> pilot on ONE tiny item (a HELLO.md saying
# « bonjour ») -> wait -> checks (file, commit, PR or local merge, item done, no refused
# permission, no raw `daemon.` key or title equal to its type, the session has messages, the level
# shown is the level applied) -> cleanup (`tmrw project delete --files`, the remote repository).
# Output: one green or red line per check, exit code 0 only when all are green.
# Only projects named `acceptance-*` are ever touched.
set -uo pipefail

budget=1
timeout_s=900
model=${ACCEPTANCE_MODEL:-claude-haiku-4-5}
keep=
local_run=
host=root@100.124.123.77
while (($#)); do
  case $1 in
    --budget) budget=$2; shift 2 ;;
    --timeout) timeout_s=$2; shift 2 ;;
    --model) model=$2; shift 2 ;;
    --keep) keep=1; shift ;;
    --local-run) local_run=1; shift ;;
    local) local_run=1; shift ;;
    -h|--help) sed -n 2,23p "$0"; exit 0 ;;
    *) host=$1; shift ;;
  esac
done

if [[ -z $local_run ]]; then
  # Send this very script to the host and run it there.
  args=(--local-run --budget "$budget" --timeout "$timeout_s" --model "$model" ${keep:+--keep})
  if [[ $host == root@* ]]; then
    user=${ACCEPTANCE_USER:-sam}
    exec ssh -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=15 "$host" \
      "su - $user -c 'XDG_RUNTIME_DIR=/run/user/\$(id -u) bash -s -- ${args[*]}'" <"$0"
  fi
  exec ssh -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=15 "$host" \
    "bash -s -- ${args[*]}" <"$0"
fi

# ---- on the host ----
export PATH="$HOME/.local/bin:$PATH"
command -v tmrw >/dev/null || { echo "no tmrw on this host" >&2; exit 2; }
command -v python3 >/dev/null || { echo "no python3 on this host" >&2; exit 2; }
data="${XDG_DATA_HOME:-$HOME/.local/share}/tmrw"
port=${ACCEPTANCE_PORT:-7420}
name="acceptance-$(date +%s)"
fails=0
path=
remote=
token=

ok() { printf 'green  %s\n' "$*"; }
bad() { printf 'RED    %s\n' "$*"; fails=$((fails + 1)); }
check() { # description, command...
  local what=$1
  shift
  if "$@" >/dev/null 2>&1; then ok "$what"; else bad "$what"; fi
}
api() { curl -fsS -H "authorization: Bearer $token" "http://127.0.0.1:$port$1"; }
command_json() { # json
  curl -fsS -X POST -H "authorization: Bearer $token" -H "origin: http://127.0.0.1:$port" \
    -H "content-type: application/json" -d "$1" "http://127.0.0.1:$port/api/commands" >/dev/null
}
# A read-only look at the journal: sql, args...
journal() {
  python3 -I - "$data/journal.db" "$@" <<'EOF'
import sqlite3, sys
db = sqlite3.connect("file:%s?mode=ro" % sys.argv[1], uri=True)
for row in db.execute(sys.argv[2], sys.argv[3:]):
    print("\t".join("" if v is None else str(v) for v in row))
EOF
}
# The items of the project: id, status, title per line, from the files of `.tmrw/backlog`.
items() {
  python3 -I - "$path/.tmrw/backlog" <<'EOF'
import os, re, sys
d = sys.argv[1]
for f in sorted(os.listdir(d)) if os.path.isdir(d) else []:
    if not f.endswith(".md"):
        continue
    text = open(os.path.join(d, f), encoding="utf-8").read()
    head = text.split("---")[1] if text.startswith("---") else ""
    def field(k):
        m = re.search(r"^%s:\s*(.*)$" % k, head, re.M)
        return m.group(1).strip().strip("\"'") if m else ""
    print("%s\t%s\t%s" % (field("id") or f[:-3], field("status"), field("title")))
EOF
}
cost_micro() {
  journal "SELECT COALESCE(SUM(u.cost_micro_usd),0) FROM turn_usage u JOIN sessions s ON s.id = u.session_id
           WHERE s.cwd = ?1 OR s.cwd LIKE ?1 || '/%'" "$path"
}

cleanup() {
  [[ -n $keep ]] && { echo "kept: $path ($name)"; return; }
  [[ -n $name && $name == acceptance-* ]] || return
  command_json "{\"cmd\":\"set_project_pilot\",\"project\":\"$path\",\"enabled\":false}" 2>/dev/null
  if [[ -n $path ]]; then
    tmrw project delete "$path" --files --yes >/dev/null 2>&1 \
      && ok "cleanup: the project and its folder are deleted" || bad "cleanup: tmrw project delete failed"
    [[ -e $path ]] && bad "cleanup: $path is still there"
  fi
  if [[ -n $remote ]]; then
    gh repo delete "$remote" --yes >/dev/null 2>&1 \
      && ok "cleanup: the remote repository $remote is deleted" \
      || bad "cleanup: delete $remote by hand (gh auth refresh -s delete_repo)"
  fi
}
finish() {
  cleanup
  if ((fails == 0)); then echo "acceptance: all green"; else echo "acceptance: $fails red"; fi
  exit $((fails == 0 ? 0 : 1))
}
trap finish EXIT

# ---- 1. the project ----
# Never on the GitHub account of whoever is logged in on the host: a remote is made only with
# ACCEPTANCE_GITHUB=1 and a gh login whose account is ACCEPTANCE_GITHUB_OWNER (a test account), and it
# must be deletable (delete_repo), else the run stays local.
github=()
if [[ ${ACCEPTANCE_GITHUB:-} == 1 && -n ${ACCEPTANCE_GITHUB_OWNER:-} ]] && command -v gh >/dev/null \
  && [[ $(gh api user -q .login 2>/dev/null) == "$ACCEPTANCE_GITHUB_OWNER" ]] \
  && gh auth status 2>&1 | grep -q delete_repo; then
  github=(--github)
fi
created=$(tmrw project new "$name" "${github[@]}" 2>&1)
path=$(sed -n 's/.*(\(\/[^)]*\)).*/\1/p' <<<"$created" | head -1)
if [[ -z $path || ! -d $path ]]; then
  bad "tmrw project new did not create the folder: $created"
  exit 1
fi
ok "project $name created at $path (${github[*]:-local mode, no remote})"
remote=$(git -C "$path" remote get-url origin 2>/dev/null | sed -E 's#^.*github.com[:/]##; s#\.git$##')
[[ -n ${github[*]:-} && -z $remote ]] && bad "the private repository was not created"

check "the project has an initial commit" git -C "$path" rev-parse --verify HEAD
check "git identity: user.name is set" test -n "$(git -C "$path" config user.name)"
check "git identity: user.email is set" test -n "$(git -C "$path" config user.email)"
mkdir -p "$path/.tmrw"
printf '{ "model": "%s", "executorModel": "%s", "strongModel": "%s" }\n' "$model" "$model" "$model" >"$path/.tmrw/tmrw.jsonc"
git -C "$path" add -A >/dev/null 2>&1
git -C "$path" commit -qm "acceptance: cheap model" >/dev/null 2>&1

# ---- 2. the daemon and the API ----
token=$(tmrw web pair --token "$name" 2>/dev/null)
if ! until_ok=$(for _ in $(seq 30); do api /api/snapshot >/dev/null 2>&1 && echo y && break; sleep 1; done) || [[ -z $until_ok ]]; then
  bad "the daemon does not answer on port $port"
  exit 1
fi
ok "the daemon answers"
for _ in $(seq 30); do
  api /api/snapshot | python3 -I -c 'import json,sys; sys.exit(0 if any(p["path"]==sys.argv[1] for p in json.load(sys.stdin)["projects"]) else 1)' "$path" && break
  sleep 1
done
check "the new project is in the snapshot" sh -c \
  'curl -fsS -H "authorization: Bearer $0" http://127.0.0.1:$1/api/snapshot | grep -q "$2"' "$token" "$port" "$path"
pid=$(api /api/snapshot | python3 -I -c 'import json,sys
for p in json.load(sys.stdin)["projects"]:
    if p["path"] == sys.argv[1]: print(p["id"])' "$path")

# ---- 3. goal sentence -> items ----
command_json "{\"cmd\":\"propose_roadmap\",\"project\":\"$path\",\"goal\":\"Ecrire un fichier HELLO.md contenant bonjour\"}" \
  || bad "the goal sentence is not accepted"
for _ in $(seq 60); do [[ -n $(items) ]] && break; sleep 2; done
if [[ -z $(items) ]]; then
  bad "the goal sentence produced no item"
  (cd "$path" && tmrw backlog add "Ecrire un fichier HELLO.md contenant bonjour" >/dev/null 2>&1)
else
  ok "the goal sentence produced $(items | wc -l) item(s)"
fi
# One tiny item only: the one about HELLO.md (else the first); the others go aside.
chosen=$(items | awk -F'\t' 'tolower($3) ~ /hello/ {print $1; exit}')
[[ -n $chosen ]] || chosen=$(items | head -1 | cut -f1)
while IFS=$'\t' read -r id status title; do
  [[ $id == "$chosen" ]] && continue
  (cd "$path" && tmrw backlog triage "$id" reject >/dev/null 2>&1)
done < <(items)
(cd "$path" && tmrw backlog triage "$chosen" accept >/dev/null 2>&1)
printf 'item chosen: %s\n' "$chosen"

# ---- 4. level of autonomy, then the pilot ----
command_json "{\"cmd\":\"set_setting\",\"scope\":\"$pid\",\"key\":\"level\",\"value\":{\"t\":\"text\",\"v\":\"autopilot\"}}" \
  || bad "the level autopilot is not accepted"
command_json "{\"cmd\":\"pilot_next\",\"project\":\"$path\"}" || bad "the pilot does not take the item"
started=$(date +%s)
state=
over=
while (($(date +%s) - started < timeout_s)); do
  state=$(items | awk -F'\t' -v id="$chosen" '$1 == id {print $2}')
  [[ $state == done ]] && break
  micro=$(cost_micro)
  if ((${micro:-0} > $(python3 -c "print(int(float('$budget') * 1000000))"))); then
    over=1
    command_json "{\"cmd\":\"set_project_pilot\",\"project\":\"$path\",\"enabled\":false}"
    break
  fi
  sleep 5
done
[[ -z $over ]] || bad "the run went over the ceiling of \$$budget (cut)"
printf 'cost so far: %s millionths of a dollar\n' "$(cost_micro)"

# ---- 5. the observable result ----
check "the item is « done » (status was: ${state:-none})" test "$state" = done
branches=$(git -C "$path" branch -a --format='%(refname:short)' | tr '\n' ' ')
head_branch=$(git -C "$path" symbolic-ref --short HEAD 2>/dev/null || echo main)
found_in=
for ref in "$head_branch" origin/"$head_branch" $(git -C "$path" for-each-ref --format='%(refname:short)' refs/heads refs/remotes); do
  if git -C "$path" cat-file -e "$ref:HELLO.md" 2>/dev/null; then found_in=$ref; break; fi
done
if [[ -n $found_in ]]; then ok "HELLO.md exists in $found_in"; else bad "HELLO.md exists in no branch ($branches)"; fi
if [[ -n $found_in ]]; then
  check "HELLO.md says bonjour" sh -c 'git -C "$0" show "$1:HELLO.md" | grep -qi bonjour' "$path" "$found_in"
fi
commits=$(git -C "$path" log --all --oneline | wc -l)
check "a commit of the item exists (commits in the repository: $commits)" test "$commits" -ge 3
if [[ -n $remote ]]; then
  prs=$(gh pr list --repo "$remote" --state all --json number,state 2>/dev/null | python3 -I -c 'import json,sys; print(len(json.load(sys.stdin)))')
  check "a pull request exists on $remote (found: ${prs:-0})" test "${prs:-0}" -ge 1
else
  check "the item was merged locally into $head_branch" git -C "$path" cat-file -e "$head_branch:HELLO.md"
fi
refused=$(journal "SELECT COUNT(*) FROM messages m JOIN sessions s ON s.id = m.session_id
   WHERE s.cwd LIKE ?1 || '/.tmrw/worktrees/%'
     AND (m.content LIKE '%Permission denied%' OR m.content LIKE '%headless mode cannot ask%')" "$path")
check "no session of the item (its worktree) has a refused permission (found: ${refused:-?})" test "${refused:-1}" = 0
snap=$(api /api/snapshot) && summary=$(api /api/summary)
# The daemon sends translation keys (`daemon.accept`…) that the web resolves: only a key the
# bundle served by the daemon does not define would show raw on a screen.
raw=$(printf '%s\n%s' "$snap" "$summary" | python3 -I -c '
import re, sys, urllib.request
base = "http://127.0.0.1:" + sys.argv[1]
keys = sorted(set(re.findall(r"\"(daemon\.[a-z_.]+)", sys.stdin.read())))
todo, seen, bundle = re.findall(r"/assets/[^\"\x27 ]+\.js", urllib.request.urlopen(base + "/").read().decode()), set(), ""
while todo:
    asset = todo.pop()
    if asset in seen:
        continue
    seen.add(asset)
    try:
        code = urllib.request.urlopen(base + asset).read().decode()
    except Exception:
        continue
    bundle += code
    todo += ["/assets/" + n for n in re.findall(r"[A-Za-z0-9_.-]+\.js", code)]
print(" ".join(k for k in keys if "\"" + k + "\"" not in bundle))' "$port")
check "every « daemon. » key of /api/snapshot and /api/summary is translated by the web ${raw:+(untranslated:$raw)}" test -z "$raw"
check "no title equal to its type in the snapshot" python3 -I -c '
import json, sys
snap = json.loads(sys.argv[1])
for kind in ("decisions", "sessions", "feed"):
    for row in snap.get(kind, []):
        title = row.get("title") or row.get("question") or ""
        if isinstance(title, str) and title and title == row.get("kind", row.get("type")):
            sys.exit(1)' "$snap"
sessions=$(printf '%s' "$snap" | python3 -I -c 'import json,sys
for s in json.load(sys.stdin)["sessions"]:
    if s["project"].startswith(sys.argv[1]) or (s.get("ticket") or "") == sys.argv[2]: print(s["id"])' "$path" "$chosen")
check "the snapshot lists the session of the item" test -n "$sessions"
visible=0
for session in $sessions; do
  n=$(journal "SELECT COUNT(*) FROM messages WHERE session_id = ?1" "$session")
  visible=$((visible + ${n:-0}))
done
check "the session of the item has visible messages ($visible)" test "$visible" -gt 0
level_now=$(api /api/snapshot | python3 -I -c 'import json,sys
for p in json.load(sys.stdin)["projects"]:
    if p["path"] == sys.argv[1]: print(p["level"], p["autonomy"], p["guard"])' "$path")
check "the level shown is the level applied (autopilot -> autonomous, fast: $level_now)" \
  test "$level_now" = "autopilot autonomous fast"
