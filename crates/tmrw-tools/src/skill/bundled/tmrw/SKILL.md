---
name: tmrw
description: "When to use each capability of the tmrw harness: the Ticket, Review and Verify tools, workflows, the pilot, the backlog and Tomorrow Source workspaces. Use it before working on a ticket, delivering a change, or delegating long work."
---

# The tmrw harness

Prefer these to the equivalent shell commands. The tools are deferred: load them with
`ToolSearch` (`select:Ticket,Review,Verify`).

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
