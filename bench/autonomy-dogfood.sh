#!/usr/bin/env bash
# The autonomy end to end, no network, no model: a throwaway repository with four items of
# `.tmrw/backlog`, an isolated daemon (HOME and XDG in a folder of its own under /var/tmp, free ports), and a scripted
# Chat Completions server (bench/autonomy-mock.py) standing in for the model. The pilot takes the
# items; the script checks what the pilot did:
#   order (an item waits for its predecessor), branch `<id>-<slug>`, doing -> done transitions,
#   merge only when the proofs ran, the workflow node of each item, the heavy-build token (two at a
#   time at most), an adhoc node for `tmrw workflow --bg`, the evening summary, the web map.
#
#   bench/autonomy-dogfood.sh [path/to/tmrw]     (default: target/debug/tmrw of this checkout)
#   KEEP=1 keeps $DOGFOOD_BASE (/var/tmp)/tmrw-dogfood.* for a look; TIMEOUT=<seconds> bounds the wait (default 300).
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tmrw="$(readlink -f "${1:-${CARGO_TARGET_DIR:-$root/target}/debug/tmrw}")"
[ -x "$tmrw" ] || { echo "no binary: $tmrw" >&2; exit 2; }
timeout="${TIMEOUT:-300}"
# Not under /tmp: the daemon leaves the temporary and cache folders out of its projects.
D="$(mktemp -d "${DOGFOOD_BASE:-/var/tmp}/tmrw-dogfood.XXXXXX")"
fails=0
pids=()

say() { printf '%s\n' "$*"; }
ok() { say "ok    $*"; }
bad() { say "FAIL  $*"; fails=$((fails + 1)); }
check() { # description, command...
  local what="$1"
  shift
  if "$@" >/dev/null 2>&1; then ok "$what"; else bad "$what"; fi
}
cleanup() {
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
  if [ -n "${KEEP:-}" ] || [ "$fails" -ne 0 ]; then say "kept: $D"; else rm -rf "$D"; fi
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

# The environment of the daemon and of everything it starts: nothing of the real home.
export HOME="$D/home" XDG_CONFIG_HOME="$D/home/config" XDG_DATA_HOME="$D/home/data" \
  XDG_STATE_HOME="$D/home/state" XDG_CACHE_HOME="$D/home/cache" XDG_RUNTIME_DIR="$D/run"
mkdir -p "$HOME" "$XDG_CONFIG_HOME/tmrw" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_RUNTIME_DIR" "$D/bin"
chmod 700 "$XDG_RUNTIME_DIR"
# Nothing of the other tools: their variables name their folders (CLAUDE_CONFIG_DIR) or their sessions.
for name in $(env | cut -d= -f1 | grep -E '^(CLAUDE|CODEX|OPENCODE|AI_AGENT|ANTHROPIC|OPENAI|GEMINI)'); do unset "$name"; done
unset TMRW_JOB_ID TMRW_TOKEN
git config --global user.name dogfood
git config --global user.email dogfood@example.test
git config --global init.defaultBranch main
git config --global protocol.file.allow always

# The model: a scripted server, and the endpoint that names it.
cat >"$D/scenario.json" <<'EOF'
{"items": [
 {"match": "Add a greeting script",
  "command": "slowbuild && printf '#!/bin/sh\\necho hello\\n' > greet.sh && git add greet.sh && git commit -qm 'Add the greeting script'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a greeting script", "scope": "greet.sh", "files": ["greet.sh"],
     "criteria": [{"text": "greet.sh prints hello", "proof_command": "sh greet.sh | grep -q hello"}]}]}},
 {"match": "Add a farewell script",
  "command": "slowbuild; if [ -f @D@/bbb2.flag ]; then printf '#!/bin/sh\\necho bye\\n' > bye.sh; else touch @D@/bbb2.flag; printf '#!/bin/sh\\necho nope\\n' > bye.sh; fi; git add bye.sh && git commit -qm 'Add the farewell script'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a farewell script", "scope": "bye.sh", "files": ["bye.sh"],
     "criteria": [{"text": "bye.sh prints bye", "proof_command": "sh bye.sh | grep -q bye"}]}]}},
 {"match": "Add a license file",
  "command": "slowbuild && echo MIT > LICENSE && git add LICENSE && git commit -qm 'Add the license file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a license file", "scope": "LICENSE", "files": ["LICENSE"],
     "criteria": [{"text": "LICENSE holds MIT"}]}]}},
 {"match": "Add a changelog file",
  "command": "slowbuild && echo '# Changes' > CHANGELOG.md && git add CHANGELOG.md && git commit -qm 'Add the changelog file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a changelog file", "scope": "CHANGELOG.md", "files": ["CHANGELOG.md"],
     "criteria": [{"text": "CHANGELOG.md has a title", "proof_command": "grep -q Changes CHANGELOG.md"}]}]}},
 {"match": "Add a contributing file",
  "command": "slowbuild && echo 'Send a pull request.' > CONTRIBUTING.md && git add CONTRIBUTING.md && git commit -qm 'Add the contributing file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a contributing file", "scope": "CONTRIBUTING.md", "files": ["CONTRIBUTING.md"],
     "criteria": [{"text": "CONTRIBUTING.md names the pull request", "proof_command": "grep -q 'pull request' CONTRIBUTING.md"}]}]}},
 {"match": "Add a security file",
  "command": "slowbuild && echo 'Mail the team.' > SECURITY.md && git add SECURITY.md && git commit -qm 'Add the security file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a security file", "scope": "SECURITY.md", "files": ["SECURITY.md"],
     "criteria": [{"text": "SECURITY.md names the team", "proof_command": "grep -q team SECURITY.md"}]}]}},
 {"match": "Add a notes file",
  "command": "echo notes > NOTES.md && git add NOTES.md && git commit -qm 'Add the notes file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a notes file", "scope": "NOTES.md", "files": ["NOTES.md"],
     "criteria": [{"text": "NOTES.md holds notes", "proof_command": "grep -q notes NOTES.md"}]}]}},
 {"match": "Add a todo file",
  "command": "echo todo > TODO.md && git add TODO.md && git commit -qm 'Add the todo file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a todo file", "scope": "TODO.md", "files": ["TODO.md"],
     "criteria": [{"text": "TODO.md holds todo", "proof_command": "grep -q todo TODO.md"}]}]}},
 {"match": "Add a credits file",
  "command": "echo credits > CREDITS.md && git add CREDITS.md && git commit -qm 'Add the credits file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a credits file", "scope": "CREDITS.md", "files": ["CREDITS.md"],
     "criteria": [{"text": "CREDITS.md holds credits", "proof_command": "grep -q credits CREDITS.md"}]}]}},
 {"match": "Add a version file",
  "command": "slowbuild && echo 1.0.0 > VERSION && git add VERSION && git commit -qm 'Add the version file'",
  "plan": {"prs": [{"key": "pr1", "title": "Add a version file", "scope": "VERSION", "files": ["VERSION"],
     "criteria": [{"text": "VERSION holds 1.0.0", "proof_command": "grep -qx 1.0.0 VERSION"}]}]}}
]}
EOF
sed -i "s|@D@|$D|g" "$D/scenario.json"
python3 "$root/bench/autonomy-mock.py" "$D/scenario.json" "$D/model.port" "$D/model.log" &
pids+=("$!")
wait_for 10 test -s "$D/model.port" || { bad "the scripted model does not start"; exit 1; }

# A heavy build the Bash tool counts (`delivery.heavyCommands`): it logs when it runs.
cat >"$D/bin/slowbuild" <<EOF
#!/bin/sh
echo "start \$(date +%s.%N)" >> "$D/slowbuild.log"
sleep 3
echo "end \$(date +%s.%N)" >> "$D/slowbuild.log"
EOF
# `gh` of a repository whose origin is a folder: a pull request is a branch, its merge a squash.
cat >"$D/bin/gh" <<EOF
#!/bin/sh
branch=\$(git rev-parse --abbrev-ref HEAD)
case "\$1 \$2" in
  "pr view") [ -f "$D/prs/\$branch" ] && cat "$D/prs/\$branch" || exit 1 ;;
  "pr create") mkdir -p "$D/prs"; echo "https://example.test/pr/\$branch" | tee "$D/prs/\$branch"; echo "create \$branch" >> "$D/gh.log" ;;
  "pr merge")
    echo "merge \$branch" >> "$D/gh.log"
    flock "$D/merge.lock" sh -c '
      set -e
      rm -rf "\$0/merger"; git clone -q "\$0/origin.git" "\$0/merger"; cd "\$0/merger"
      git fetch -q origin "\$1"; git merge --squash -q FETCH_HEAD
      git commit -q -m "Merge \$1"; git push -q origin main' "$D" "\$branch" ;;
  "repo view") echo main ;;
  *) exit 1 ;;
esac
EOF
chmod +x "$D/bin/slowbuild" "$D/bin/gh"
export PATH="$D/bin:$PATH"

web_port="$(free_port)"
# The old first-run assistant left `autonomy: cautious` in the user file: the level chosen for the
# project (autopilot) must win, so the sessions of the pilot (headless, nobody to approve) write
# and commit in their worktree.
cat >"$XDG_CONFIG_HOME/tmrw/tmrw.jsonc" <<EOF
{
  "autonomy": "cautious",
  "projects": { "$D/proj": { "level": "autopilot" } },
  "executorModel": "mock/m",
  "strongModel": "mock/m",
  "endpoints": { "mock": { "base_url": "http://127.0.0.1:$(cat "$D/model.port")/v1", "local": true, "models": ["m"] } },
  "delivery": { "heavyCommands": ["slowbuild"] },
  "web": { "port": $web_port }
}
EOF

# The project: a bare origin, a checkout, three items.
git init -q --bare "$D/origin.git"
git clone -q "$D/origin.git" "$D/proj" 2>/dev/null
cd "$D/proj" || exit 1
mkdir -p .tmrw/backlog .tmrw/roadmap
printf '{ "maxConcurrent": 3 }\n' >.tmrw/tmrw.jsonc
printf '# demo\n' >README.md
cat >.tmrw/roadmap/v1.md <<'EOF'
---
id: v1
title: "First release"
horizon: now
---
EOF
item() { # id slug title rank after-lines criterion
  cat >".tmrw/backlog/$1-$2.md" <<EOF
---
id: $1
title: "$3"
status: todo
milestone: v1
rank: $4
$5criteria:
  - {"text": "$6"}
---
$3
EOF
}
item aaa1 add-a-greeting-script "Add a greeting script" a "" "greet.sh prints hello"
item bbb2 add-a-farewell-script "Add a farewell script" b "after:
  - aaa1
" "bye.sh prints bye"
item ccc3 add-a-version-file "Add a version file" c "" "VERSION holds 1.0.0"
git add -A && git commit -qm "demo: three items" && git push -q origin HEAD:main
git remote set-head origin main >/dev/null 2>&1
check "the backlog reads" "$tmrw" backlog check

# The daemon, and the pilot on.
"$tmrw" daemon run >"$D/daemon.out" 2>&1 &
pids+=("$!")
wait_for 30 "$tmrw" daemon status || { bad "the daemon does not answer"; cat "$D/daemon.out"; exit 1; }
"$tmrw" project add >/dev/null 2>&1 || bad "the project is not added"
"$tmrw" pilot on >/dev/null 2>&1 || bad "the pilot does not start"

# bbb2 writes a wrong farewell the first time: its proof refuses it, nothing is merged, a second
# executor gets the report and the merge comes only then.
settled() {
  git -C "$D/proj" pull -q --ff-only origin main 2>/dev/null
  [ "$(grep -l '^status: done' "$D/proj/.tmrw/backlog/"*.md | wc -l)" -eq 3 ]
}
say "waiting for the items (up to ${timeout}s)"
wait_for "$timeout" settled || bad "the items are not settled after ${timeout}s"

# What happened.
cd "$D/proj" || exit 1
check "the three items are done" settled
check "the deliveries are in main, with the farewell of the second attempt" sh -c 'test -f greet.sh && grep -q bye bye.sh && test -f VERSION'
check "bbb2 was merged once, after a second attempt (the proof refused the first)" sh -c '
  [ "$(grep -c "merge bbb2" "$0/gh.log")" -eq 1 ] && [ "$(sqlite3 "$1" "select max(attempt) from task_node_events where branch like \"bbb2%\"")" -eq 2 ]' "$D" "$XDG_DATA_HOME/tmrw/journal.db"
check "the criteria of aaa1 hold the proof that ran" sh -c 'grep -q "greet.sh prints hello" .tmrw/backlog/aaa1-*.md && grep -q "sh greet.sh" .tmrw/backlog/aaa1-*.md'
check "the branch of each item carries its id and slug" sh -c 'grep -q "create aaa1-add-a-greeting-script" "$0/gh.log" && grep -q "create bbb2-add-a-farewell-script" "$0/gh.log" && grep -q "create ccc3-add-a-version-file" "$0/gh.log"' "$D"
check "bbb2 waits for aaa1 (merged after it)" sh -c '
  a=$(grep -n "merge aaa1" "$0/gh.log" | cut -d: -f1); b=$(grep -n "merge bbb2" "$0/gh.log" | cut -d: -f1)
  [ -n "$a" ] && [ -n "$b" ] && [ "$a" -lt "$b" ]' "$D"
check "aaa1 went through todo, doing, done, in commits of main" sh -c '
  h=$(git log --reverse -p --format= -- .tmrw/backlog/aaa1-*.md | grep "^+status:" | tr -d "\n")
  [ "$h" = "+status: todo+status: doing+status: done" ]'
check "a planner and a cold review ran against the scripted model" sh -c 'grep -q "\"kind\": \"plan\"" "$0/model.log" && grep -q "\"kind\": \"review\"" "$0/model.log"' "$D"
db="$XDG_DATA_HOME/tmrw/journal.db"
check "each item has a plan node and a pr node that ended done" sh -c '
  n=$(sqlite3 "$0" "select kind || state from task_node_events"); echo "$n" | grep -q plandone && echo "$n" | grep -q prdone' "$db"

# An item with a criterion no proof command can decide: at the Autopilot level of this project it
# merges by itself once its proofs and review are green; a level that holds merges keeps it in `test`.
cd "$D/proj" || exit 1
item ddd4 add-a-license-file "Add a license file" d "after:
  - ccc3
" "LICENSE holds MIT"
git add -A && git commit -qm "demo: a fourth item" && git push -q origin HEAD:main
merged() { git -C "$D/proj" pull -q --ff-only origin main 2>/dev/null; grep -q '^status: done' "$D/proj/.tmrw/backlog/ddd4-"*.md; }
check "ddd4 (a criterion with no proof command) merges by itself at the Autopilot level" wait_for 120 merged
check "its pull request was opened and merged once" sh -c 'grep -q "create ddd4-add-a-license-file" "$0/gh.log" && [ "$(grep -c "merge ddd4" "$0/gh.log")" -eq 1 ]' "$D"
check "its pull request is linked on the item" sh -c 'grep -q "example.test/pr/ddd4" .tmrw/backlog/ddd4-*.md'

# A workflow started by hand with --bg is an adhoc node of the graph.
cat >"$D/adhoc.js" <<'EOF'
export const meta = { name: 'adhoc', description: 'say hello', phases: ['Say'] }
await phase('Say', () => agent({ prompt: 'Say hello', model: 'mock/m' }))
return 'said'
EOF
"$tmrw" workflow "$D/adhoc.js" --bg >"$D/adhoc.out" 2>&1
check "the workflow started with --bg answers" test "$?" -eq 0
adhoc_done() { sqlite3 "$db" "select state from task_node_events where kind = 'adhoc'" | grep -q done; }
check "its adhoc node reaches done in the graph" wait_for 40 adhoc_done

# The pilot « Je valide »: each merge is asked. The item that waits for its merge holds only itself and
# the item that follows it (`after`); the independent item goes on and asks its merge too.
cd "$D/proj" || exit 1
item eee5 add-a-changelog-file "Add a changelog file" e "" "CHANGELOG.md has a title"
item fff6 add-a-contributing-file "Add a contributing file" f "" "CONTRIBUTING.md names the pull request"
item ggg7 add-a-security-file "Add a security file" g "after:
  - eee5
" "SECURITY.md names the team"
git add -A && git commit -qm "demo: three items for the pilot Je valide" && git push -q origin HEAD:main
"$tmrw" pilot on validate >/dev/null 2>&1 || bad "the pilot does not switch to Je valide"
merges_asked() {
  [ "$(sqlite3 "$db" "select count(*) from decisions d where d.kind = 'merge' and d.state = 'pending'
    and (d.question like '%item:eee5%' or d.question like '%item:fff6%') and not exists (select 1 from decisions l where l.id = d.id and l.seq > d.seq)")" -eq 2 ]
}
check "Je valide: the merges of eee5 and fff6 wait in the inbox, the pilot went on with the independent one" wait_for 120 merges_asked
check "Je valide: nothing of the two was merged" sh -c '! grep -q "merge eee5" "$0/gh.log" && ! grep -q "merge fff6" "$0/gh.log"' "$D"
check "Je valide: ggg7 (after eee5) is not started while eee5 waits" sh -c '! grep -q "create ggg7" "$0/gh.log" && ! grep -q "Add a security file" "$0/model.log"' "$D"

# The web: the map of the backlog, the summary of the day.
token="$("$tmrw" web pair --token dogfood 2>/dev/null)"
api() { curl -fsS -H "authorization: Bearer $token" "http://127.0.0.1:$web_port$1"; }
wait_for 20 api /api/snapshot || bad "the web does not answer"
api /api/snapshot >"$D/snapshot.json" 2>/dev/null
api /api/summary >"$D/summary.json" 2>/dev/null
api /api/backlog >"$D/backlog.json" 2>/dev/null
check "the web map lists the items with their status and proof" python3 - "$D/backlog.json" <<'EOF'
import json, sys
items = {i["id"]: i for i in json.load(open(sys.argv[1]))["items"]}
assert items["aaa1"]["status"] == "done" and items["bbb2"]["status"] == "done", items
assert items["ccc3"]["status"] == "done", items["ccc3"]
assert items["aaa1"]["criteria"][0]["proof"], items["aaa1"]
EOF
check "the web counts the deliveries of today (the periods of the snapshot)" python3 - "$D/snapshot.json" <<'EOF'
import json, sys
today = next(p for p in json.load(open(sys.argv[1]))["periods"] if p["id"] == "today")
assert today["delivered"] == 4, today
EOF
check "the summary of the day counts four deliveries (the merges waiting for Je valide are not)" sh -c 'grep -Eq "\"delivered\": ?4" "$0/summary.json"' "$D"

check "the projects of the snapshot are the registry folders, never a worktree of an item" python3 - "$D/snapshot.json" <<'EOF'
import json, sys
paths = [p["path"] for p in json.load(open(sys.argv[1]))["projects"]]
assert paths and not any(".tmrw/worktrees" in p for p in paths), paths
EOF
check "the sessions of the executors carry their item, in their project" python3 - "$D/snapshot.json" <<'EOF'
import json, sys
sessions = json.load(open(sys.argv[1]))["sessions"]
tickets = " ".join(s["ticket"] or "" for s in sessions)
assert all(i in tickets for i in ("aaa1", "bbb2", "ccc3")), tickets
assert not any(".tmrw/worktrees" in s["project"] for s in sessions), sessions
EOF
check "the snapshot lists the items the pilot delivered, with their pull request" python3 - "$D/snapshot.json" <<'EOF'
import json, sys
done = {d["id"]: d for d in json.load(open(sys.argv[1]))["delivered"]}
assert {"aaa1", "bbb2", "ccc3", "ddd4"} <= set(done) and not {"eee5", "fff6"} & set(done), done
assert all(done[i]["pr"] and "example.test/pr/" in done[i]["pr"] for i in ("aaa1", "bbb2", "ccc3", "ddd4")), done
EOF

# The level of autonomy. The project of this run is set to « Autopilote » (autonomous sessions, fast
# guard, merges by itself, which is why its items merged); the pilot « Je valide » above is an older
# setting set by hand, and it wins: the level in force reads « Je valide les livraisons ». Choosing a
# level sets the three behind it, in the user file, never in the repository.
check "an older setting set by hand (the pilot Je valide) wins: the level in force is deliveries" python3 - "$D/snapshot.json" <<'EOF'
import json, sys
project = json.load(open(sys.argv[1]))["projects"][0]
assert project["level"] == "validate_deliveries", project
EOF
pid="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["projects"][0]["id"])' "$D/snapshot.json")"
choose_level() { # level
  curl -fsS -X POST -H "authorization: Bearer $token" -H "origin: http://127.0.0.1:$web_port" \
    -H "content-type: application/json" \
    -d "{\"cmd\":\"set_setting\",\"scope\":\"$pid\",\"key\":\"level\",\"value\":{\"t\":\"text\",\"v\":\"$1\"}}" \
    "http://127.0.0.1:$web_port/api/commands" >/dev/null 2>&1 || bad "the level $1 is not accepted"
  api /api/snapshot >"$D/snapshot-$1.json" 2>/dev/null
}
level_is() { # level, autonomy, guard, pilot
  python3 - "$D/snapshot-$1.json" "$@" <<'EOF'
import json, sys
project = json.load(open(sys.argv[1]))["projects"][0]
assert [project[k] for k in ("level", "autonomy", "guard", "pilot")] == sys.argv[2:], project
EOF
}
choose_level autopilot
check "« Autopilote » sets autonomous sessions, the fast guard and ends the pilot Je valide" level_is autopilot autonomous fast always
choose_level validate_deliveries
check "« Je valide les livraisons » sets balanced sessions and the cold review" level_is validate_deliveries balanced safe always
choose_level validate_all
check "« Je valide tout » sets prudent sessions" level_is validate_all cautious safe always
check "the level is in the user file and not in the repository" sh -c '
  grep -q validate_all "$XDG_CONFIG_HOME/tmrw/tmrw.jsonc" && ! grep -rq "level" "$0/.tmrw/tmrw.jsonc"' "$D/proj"

# A new project goes one item at a time, so the two builds overlap only once items are free to run together.
check "the heavy builds ran two at a time, never three" python3 - "$D/slowbuild.log" <<'EOF'
import sys
events = sorted((float(l.split()[1]), 1 if l.startswith("start") else -1)
                for l in open(sys.argv[1]) if l.strip())
level = peak = 0
for _, delta in events:
    level += delta
    peak = max(peak, level)
assert peak == 2, peak
EOF
# A new project, empty, with no remote: created by `project new`, git knows nobody, then a name is given;
# the first item is delivered on the machine, the order of the items holds (rank, then after).
git config --global --unset user.name
git config --global --unset user.email
mkdir -p "$HOME/Workspace"
"$tmrw" project new fresh >"$D/new.out" 2>&1 </dev/null
fresh="$HOME/Workspace/fresh"
check "project new makes the folder with its .tmrw/AGENTS.md" test -f "$fresh/.tmrw/AGENTS.md"
check "git without an identity: nothing is committed, and the message says what to do" sh -c '
  ! git -C "$0" rev-parse --verify -q HEAD && grep -q "tmrw project identity" "$1"' "$fresh" "$D/new.out"
cd "$fresh" || exit 1
"$tmrw" project identity "Fresh Dev" fresh@example.test >"$D/identity.out" 2>&1 </dev/null || bad "the identity is not set"
check "the identity is set for this project only" sh -c '
  [ "$(git -C "$0" config --local user.email)" = fresh@example.test ] && ! git config --global user.email' "$fresh"
check "the first commit holds .tmrw/AGENTS.md, signed with that identity" sh -c '
  [ "$(git -C "$0" rev-list --count HEAD)" -eq 1 ] && git -C "$0" ls-tree -r --name-only HEAD | grep -q "^.tmrw/AGENTS.md$" \
  && [ "$(git -C "$0" log -1 --format=%ae)" = fresh@example.test ]' "$fresh"
check "the project has no remote" sh -c '! git -C "$0" remote get-url origin' "$fresh"
git config --global user.name dogfood
git config --global user.email dogfood@example.test
mkdir -p .tmrw/backlog .tmrw/roadmap
cp "$D/proj/.tmrw/roadmap/v1.md" .tmrw/roadmap/v1.md
item() { # id slug title rank after-lines criterion
  cat >".tmrw/backlog/$1-$2.md" <<EOF
---
id: $1
title: "$3"
status: todo
milestone: v1
rank: $4
$5criteria:
  - {"text": "$6"}
---
$3
EOF
}
item nnn1 add-a-notes-file "Add a notes file" b "" "NOTES.md holds notes"
item nnn2 add-a-todo-file "Add a todo file" a "after:
  - nnn1
" "TODO.md holds todo"
item nnn3 add-a-credits-file "Add a credits file" c "" "CREDITS.md holds credits"
git add -A && git commit -qm "demo: three items" >/dev/null
listed() { api /api/snapshot | python3 -c 'import json,sys; sys.exit(0 if any(p["path"] == sys.argv[1] for p in json.load(sys.stdin)["projects"]) else 1)' "$fresh"; }
wait_for 60 listed
api /api/snapshot >"$D/snapshot-fresh.json" 2>/dev/null
fresh_id="$(python3 - "$D/snapshot-fresh.json" "$fresh" <<'EOF'
import json, sys
print(next(p["id"] for p in json.load(open(sys.argv[1]))["projects"] if p["path"] == sys.argv[2]))
EOF
)"
[ -n "$fresh_id" ] || bad "the daemon does not list the new project"
choose_level_of() { # project id, level
  curl -fsS -X POST -H "authorization: Bearer $token" -H "origin: http://127.0.0.1:$web_port" \
    -H "content-type: application/json" \
    -d "{\"cmd\":\"set_setting\",\"scope\":\"$1\",\"key\":\"level\",\"value\":{\"t\":\"text\",\"v\":\"$2\"}}" \
    "http://127.0.0.1:$web_port/api/commands" >/dev/null 2>&1 || bad "the level $2 is not accepted"
}
choose_level_of "$fresh_id" autopilot
fresh_settled() { [ "$(grep -l '^status: done' "$fresh/.tmrw/backlog/"*.md 2>/dev/null | wc -l)" -eq 3 ]; }
say "waiting for the new project (up to ${timeout}s)"
wait_for "$timeout" fresh_settled || bad "the items of the new project are not settled after ${timeout}s"
check "the first item is delivered on the machine, without a remote and without a pull request" sh -c '
  test -f "$0/NOTES.md" && ! git -C "$0" remote | grep -q . && ! grep -q "nnn" "$1/gh.log"' "$fresh" "$D"
check "each delivery is one commit, titled by its item" sh -c '
  for n in nnn1-add-a-notes-file nnn2-add-a-todo-file nnn3-add-a-credits-file; do
    [ "$(git -C "$0" log --format=%s | grep -c "^$n: ")" -eq 1 ] || exit 1
  done' "$fresh"
check "the order holds: nnn1 is delivered first, before nnn2 (after) and nnn3" sh -c '
  git -C "$0" log --reverse --format=%s | grep -m1 "^nnn[0-9]-" | grep -q "^nnn1-"' "$fresh"
check "nothing of the new project went to a remote or to gh" sh -c '! git -C "$0" remote | grep -q . && ! grep -q nnn "$1/gh.log"' "$fresh" "$D"

if [ "$fails" -eq 0 ]; then say "autonomy dogfood: all green"; else say "autonomy dogfood: $fails failed"; fi
exit "$([ "$fails" -eq 0 ] && echo 0 || echo 1)"
