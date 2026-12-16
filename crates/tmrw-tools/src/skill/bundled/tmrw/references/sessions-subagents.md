# Sessions and sub-agents

- A session is one conversation with a model, journaled in SQLite (`tmrw db`). `tmrw resume`
  continues one, `tmrw fork` branches it, `tmrw session list|archive|delete` manages them.
- `tmrw -p` is headless: `--output-format stream-json` gives the `system/init` line (see
  `tomorrow-fields.md`), the messages and a final result.
- Sub-agents: `Task` starts one with its own context; it reports back once. `SendMessage` talks to a
  running one, `ListAgents` lists them, `TaskStop` ends one. Use one to isolate volume (logs,
  wide searches), not to split work you can do directly.
- Agents are Markdown files with a frontmatter (`tmrw agent list|create`); `tomorrow.role` marks
  reviewers.
- `EnterWorktree` / `ExitWorktree` give the session its own checkout; stay in the one you were given.
- `TeamCreate` / `TeamDelete` run several agents as a team.
- Commands: see `generated/cli.md` (`tmrw session`, `tmrw agents`, `tmrw attach`, `tmrw logs`).
