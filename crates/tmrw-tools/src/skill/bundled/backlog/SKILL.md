---
name: backlog
description: "Read and write the tracked backlog of a project: one Markdown file per item under `.tmrw/backlog/`, one per milestone under `.tmrw/roadmap/`. Use it before creating, editing, ordering or importing items, or when `tmrw backlog check` reports a problem."
---

# The tracked backlog

The backlog lives in the repository, versioned with the code. The daemon, the web client and the
pilot read these files; they are the truth.

To a person, name an item by its title (« Add the login page »), never by its id alone: the id is
for the files and the commands.

## Files

- `.tmrw/backlog/<id>-<slug>.md`: one item. The id is 4 characters of `a-z2-7`, unique; the slug
  comes from the title.
- `.tmrw/roadmap/<id>.md`: one milestone.
- `.tmrw/archive/<milestone>/`: the done items of an archived milestone.

A file is a frontmatter between two `---` lines, then a free Markdown body. A value is written
plain when it holds only letters, digits, `_` and `-`, else as a JSON string (`"Fix: login"`). A
list is a key alone, then one `  - ` line per entry.

## An item

```item
---
id: k7m2
title: "Add the login page"
status: todo
milestone: launch
rank: n
criteria:
  - {"text":"The page shows an email field and a password field"}
  - {"text":"A wrong password shows an error","proof":"cargo test login_error"}
links:
  - {"kind":"pr","url":"https://github.com/me/app/pull/12"}
---
Free text: context, notes, what to avoid.
```

```item
---
id: p3q4
title: "Redirect after login"
status: proposed
milestone: launch
rank: t
after:
  - k7m2
---
```

- `status`: `proposed` (suggested, the person has not accepted it), `framing` (its sheet is being
  written, or waits for an answer), `ready` (framed: the pilot takes it before a `todo` one), `todo`,
  `doing`, `test` (waits for the person to try it), `done`, `blocked`. `framing` and `ready` are
  written `status: todo` with `stage: framing` or `stage: ready`, so an older tmrw reads them as
  `todo`. An item goes to `ready` only through `framing` (or from `todo`); set them with
  `tmrw backlog status`. `ready` needs a framed item: a `goal`, `criteria` and a `verify`
  command; otherwise it stays in `framing`.
- `milestone`: the id of a milestone; omit it for an item outside any.
- `after`: the ids of the items that must be `done` before this one starts. The pilot takes an item
  only then, and starts independent items together. An unknown id or a cycle is a problem. Name an
  item only when this one really needs its code (it calls what the other creates); an order of
  reading, a theme in common or a file both touch is no dependency: leave them in parallel, the
  conflicts are settled at the merge. The same holds for the `after` of `subtasks`.
- `criteria`: what proves the item is done, one JSON object per line: `text`, and `proof` (a test
  or a command that was run and passed) once it holds. Write criteria a person can check.
- `links`: `kind` is `pr`, `issue` or `preview`.
- The sheet, all optional: `goal`, `verify` (the command that proves it is done), `budget_tokens`;
  `review` and `review_reason` belong to the person: never set them. A choice the person must make
  goes in `decisions` with `reversible: false`; anything else, take the recommended option. The lists
  `out_of_scope` and `assumptions` (one JSON string per line), `subtasks` (`{"title", "after"}`,
  `after` naming earlier sub-tasks by title or items by id), `decisions` (`{"question", "options",
  "recommended", "reversible", "why", "answer"}`, `answer` once decided) and `skills_used`
  (`{"name", "tokens"}`).

## A milestone

```milestone
---
id: launch
title: "Launch"
horizon: now
appetite: 12
due: "2027-01-31"
pilot: auto
---
Notes.
```

- `horizon`: `now`, `next` or `later`. `appetite`: days. `due`: `YYYY-MM-DD`.
- `pilot` (optional): `auto`, `manual` or `night`, how the pilot works on its items.

## The rank: never by hand

`rank` orders the items by a fractional key, so that moving an item rewrites its file only.
Never edit or invent a rank by hand: ask for the move (the web client, or the store through the
daemon). A new item takes the last place by itself. Two items with the same rank are a problem.

## Commands

- `tmrw backlog check`: lists what is wrong (unreadable frontmatter, invalid status, duplicate id
  or rank, unknown milestone, unknown `after`, cycle). Exit code 1 when there is any. Run it after
  every edit of these files.
- `tmrw backlog import [--from docs/backlog.md]`: turns a backlog file into items (a milestone per
  section, `done` for the checked boxes). It keeps the old file and refuses a backlog that already
  has items. A project has one source of tickets: after an import, drop `tickets.source`, or the
  pilot stops and says why.
- `tmrw backlog add "<title>" [--body "..."] [--milestone <id>]`: files a `proposed` item at the
  end of the backlog. Nothing is notified or reordered; the person decides. In a conversation,
  file an item only when the person asks for it (« fais-en un ticket », `/frame`, « ajoute au
  backlog »); otherwise say what you found and let them choose. A pilot's session may file what
  it found (a bug, a sub-task, a risk) instead of widening the item it works on.
- `tmrw backlog status <id> <status>`: moves an item; a move out of order is refused.
- `tmrw backlog sheet <id> [--from <file.json|->]`: prints the sheet as JSON, or replaces it.
- `tmrw backlog split <id>`: files the `subtasks` of the sheet as sub-items (`parent`), each one
  waiting for what its `after` names; those already filed are kept.
- `tmrw backlog propose [--write] [--goal "..."]`: proposes a roadmap from the repository (README
  and TODO boxes, `TODO`/`FIXME` comments, open issues). Without `--write` it only shows it; with
  `--write` it keeps it as `proposed` items, which the pilot does not take until they are moved to
  `todo`. See the `roadmap` skill.

## What the engine writes

The pilot writes the status of an item itself, in one commit that holds only item files, on the
default branch: `doing` when it takes the item, then `test` (a criterion has no proof that ran,
so the PR waits for the person) or `done`; back to `todo`, with why at the end of the body, when
it fails. It also fills `criteria` (when empty), each `proof` (the command that passed), and adds
the PR to `links`. The branch, the worktree and the PR title of an item start with its file name
without `.md` (`k7m2-add-the-login-page`), so GitHub finds the item again. When the project has
both `.tmrw/backlog` and the default `docs/backlog.md`, the file is ignored and the daemon says so.

## Rules

- One file per element; never rewrite the others to change one.
- Keep ids, never reuse one. Do not rename a file by hand: the slug follows the title.
- A `docs/backlog.md` file is an archive once `.tmrw/backlog` exists: never write it, tick no box in it. Every status, note and new item goes to `.tmrw/backlog`.
- Set `status: done` only when every criterion holds, with its proof. During a pilot's work, leave the item file alone: the engine writes it.
