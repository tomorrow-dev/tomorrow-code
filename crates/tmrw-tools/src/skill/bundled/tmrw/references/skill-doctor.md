# Skills and `/skill-doctor`

- Skills are folders with a `SKILL.md`; the description decides when one loads, the body is read
  on use, `references/` files on demand. `tmrw skill eval` measures how well a description triggers.
- `/skill-doctor` lists, from the journal of tmrw, what each skill costs in context and how often it
  was used; hide the unused ones with `skillOverrides` (see `settings.md`).
- `tmrw skills proposed|accept|reject` handle skills the agent proposed from its work.
- Roots, lowest to highest: bundled, plugins, user (`~/.claude/skills`), project (`.claude/skills`,
  `.tmrw/skills`). `tmrw debug skill <name>` shows which one wins.
