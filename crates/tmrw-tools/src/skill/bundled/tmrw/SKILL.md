---
name: tmrw
description: "The one entry point to know the tmrw harness: which tool or command to use for a ticket, a review, a proof, a page to show, a question, long work, the pilot, the backlog, settings, hooks, quotas, MCP, memory. Read it before answering a question about tmrw or working with its tools."
---

# The tmrw harness

<!-- core -->
Prefer these to the equivalent shell commands. The tools are deferred: load them with
`ToolSearch` (`select:Ticket,Review,Verify,Artifact,AskUserQuestion`). Facts about tmrw (commands,
settings, hook events, API routes) are in `references/generated/`: read them, never answer from memory.

## Tools

- `Ticket`: the tracked ticket of the session. `read` its sheet before starting; `ask` a decision
  (options, recommendation, `reversible`) instead of stopping, then take the recommended option
  (`reversible: false` waits for the person); `answer` by index; `split` files sub-tickets.
  Cite a ticket by its title, never by its id alone.
- `Verify`: the project's declared verification. Run it after your last edit and quote its result
  before saying you are done.
- `Review`: a cold review of the diff in a fresh context. Run it before delivering more than a few
  lines; fix what a `VERDICT: block` reports.
- `Artifact`: publishes an HTML or Markdown file as a page the person opens from the web client.
  A mockup, a report or a diagram is published, never left as a file nobody sees.
- `AskUserQuestion`: the only way to ask the person; a question in plain text reaches nobody. In a
  pilot session it waits in « À toi »: finish what does not depend on it, then stop.
- `tmrw capture <address> --out <folder>`: desktop, mobile and dark screenshots of a page, with
  the console errors.

## Capabilities

- Long or parallel work: `tmrw workflow` runs a script of agents (skill `workflow-authoring`).
- The pilot (`tmrw pilot`, `tmrw goal`, `tmrw autopilot`) runs one session per ready ticket of the
  backlog, within the quotas of the account.
- Sub-agents: `Task`, `SendMessage`, `ListAgents`; a worktree with `EnterWorktree`.
- Memory: files that outlive the session. `/context` shows what fills the window,
  `/compact` shrinks it; `/skill-doctor` shows what each skill costs and is used for.
- A design choice: one `Artifact` per direction, then `AskUserQuestion` with the page as `preview`.

## Which reference to read

Read the file when the question is about its subject. Paths are under `references/`.

- `sessions-subagents.md`: sessions, sub-agents, worktrees, teams, resume and fork.
- `pilot-autonomy.md`: the pilot, autonomy levels, the inbox and « À toi ».
- `backlog.md`: the format of the items, `tmrw backlog`, the states of an item.
- `roadmap.md`: proposing a roadmap for a project with no backlog.
- `workflows.md`: `tmrw workflow`, `tmrw batch`, schedules and triggers.
- `hooks.md`: writing a hook, how events, matchers and outputs work.
- `settings.md`: where settings live, scopes, `skillOverrides`.
- `tomorrow-fields.md`: the `tomorrow.*` fields of plugins, agents and `-p` lines.
- `context-cost-compaction.md`: the context window, cost, compaction, effort.
- `accounts-quotas.md`: accounts, failover, the quota window and the pilot's pace.
- `mcp.md`: MCP servers, `tmrw mcp`, the channel extension.
- `sandbox-policy.md`: permissions, the sandbox, the guard, `tmrw policy`.
- `tomorrow-source.md`: Tomorrow Source workspaces.
- `web-api.md`: the web client and the `/api/v1` HTTP API.
- `memory.md`: what is remembered and where.
- `skill-doctor.md`: skills, their overrides, their cost.
- `tools.md`: every tool of a session and when to use it.
- `generated/cli.md`, `generated/settings.md`, `generated/hooks.md`, `generated/api.md`: one line per
  command, setting, hook event and route, written from the code.
<!-- /core -->
