# Memory

- Project instructions: `CLAUDE.md` or `AGENTS.md` at the root, read at the start of a session
  (`InstructionsLoaded` hook). Keep them short: commands, a map of the code, traps.
- Auto-memory: Markdown files under the project's memory folder with an index `MEMORY.md`; a
  memory is one fact with its reason. `autoDreamEnabled` lets the agent consolidate them.
- Agent memory: an agent with a `memory` field keeps its own notes between runs.
- Do not store what the code, the git log or the backlog already says.
- Memory can be stale: check a named file or function exists before acting on it.
