# The `tomorrow.*` fields

The public interface by which a Claude Code plugin tells tmrw its method, proofs and review agents.
Claude Code ignores them. The full spec is `docs/internal/specs/3-tomorrow-fields.md`.

- `plugin.json`, block `tomorrow`: `version` (1, required with any other field); `method` (phase to
  skill: `frame`, `deliver`, `verify`, `review`; present, it disables the built-in method);
  `proofs` (commands run in order from the worktree root, all at 0 before « Livré »); `boundary`
  (`sizes` of ticket the person decides; `commands` that escalate when they exit non-zero);
  `{base}` in those commands is the merge-base commit.
- Agent frontmatter: `tomorrow.role` is `reviewer` or `security`; their report starts with
  `VERDICT: ok` or `VERDICT: block`.
- `tmrw -p` line `system/init`: `tomorrow.untrusted_ran` lists what the folder runs without
  approval (keys `hook:`, `mcp:`, `helper:statusLine:`, `allow:`, `directory:`, `plugin:`).
- `tmrw -p` line `system/judge` (stream-json): one per verdict of the judge of grey zones, with
  `decision` (`allow`, `deny`, `ask`, `failed`), `reason`, `error`, `backend`, `ms`, `cost_usd`.
- MCP extension `tomorrow/decision`: a channel server declares it to receive
  `notifications/tomorrow/decision_request` and answer with `notifications/tomorrow/decision`;
  `notifications/tomorrow/notice` carries notifications.
- Ticket source `tickets.source: "cmd:<exe> [args]"`: a program answering `list`, `goals`, `create`,
  `update`, `reorder` as one JSON line each.
- An unknown field is ignored with a warning; a change of meaning is version 2.
