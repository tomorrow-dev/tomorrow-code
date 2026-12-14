---
name: tmrw
description: "When to use each capability of the tmrw harness: the Ticket, Review and Verify tools, Artifact pages, structured questions, captures, workflows, the pilot, the backlog and Tomorrow Source workspaces. Use it before working on a ticket, delivering a change, showing a mockup, asking the person, or delegating long work."
---

# The tmrw harness

Prefer these to the equivalent shell commands. The tools are deferred: load them with
`ToolSearch` (`select:Ticket,Review,Verify,Artifact,AskUserQuestion`).

## Tools

- `Ticket`: the tracked ticket of the session, or the one `id` names. `read` its sheet before
  starting; `ask` a decision (options, recommendation, `reversible`) instead of stopping, then
  take the recommended option and go on (a decision with `reversible: false` waits for the
  person: do not act on it); `answer` a decision by index; `split` files the sub-tasks of the
  sheet as sub-tickets.
- Names: in a commit, a message or a question, cite a ticket and a step by their title, never
  by the id alone nor the heading `# Task` of a card.
- `Verify`: the project's declared verification (tmrw config or `tomorrow.proofs`, else the
  command CLAUDE.md or AGENTS.md names, else `.tomorrow-skills/check`). Run it after your last
  edit and quote its result before saying you are done.
- `Review`: a cold review of the current diff in a fresh context. Run it before delivering a
  change of more than a few lines; fix what a `VERDICT: block` reports.
- `Artifact`: publishes an HTML or Markdown file as a page the person opens from the web
  client (`/a/<id>`). A mockup, a report, a diagram, anything the person should see rather
  than read in a terminal is published, never left as a file in the worktree: nobody sees
  the worktree.
- `AskUserQuestion`: the only way to ask the person. Never end with a question in text: it
  reaches nobody. In a session of the pilot the question waits in « À toi » and the step
  starts again with the answer; finish and commit what does not depend on it, then stop.
- `tmrw capture <address> --out <folder>`: desktop.png (1440 px), mobile.png (390 px) and
  dark.png of a page, whole, with the errors of the console. Use it to look at a screen; the
  captures of the proof of a step are the engine's, taken once the step ends on the dev server
  of the worktree: never build anything to do without them.

## A choice between designs

Publish each direction as its own page with `Artifact` (at least two), then ask the choice
with `AskUserQuestion`: one option per direction, the `preview` of each option the link
`/a/<id>` of its page. The engine captures each page at 1440 and 390 px and shows them in
« À toi » beside the options.

## Workflows

- Long or parallel work: `tmrw workflow` runs a script of agents; the `workflow-authoring` skill
  explains how to write one.
- The pilot (`tmrw pilot`, `tmrw goal`) takes ready tickets from the backlog and runs one session
  per ticket; that session starts with the ticket's brief.

## Backlog

- `.tmrw/backlog/` is the truth: `tmrw backlog` lists, creates and edits items; the `backlog`
  skill gives the file format. A ticket goes `framing` → `ready` → work. Create a ticket only
  when the person asks for one.

## Tomorrow Source

- When the project is a Tomorrow Source workspace, isolated agents work in its worktrees: stay
  in the one you were given.
