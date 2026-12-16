# Context, cost, compaction

- `/context` shows what fills the window: system prompt, tools, skills, memory, messages.
  Deferred tools cost only their name until `ToolSearch` loads them.
- `/compact` summarises the conversation; automatic compaction runs near the limit. Hooks
  `PreCompact` and `PostCompact` fire around it. After compaction, re-read what you need.
- Cost: `tmrw usage` and `tmrw stats` report spend; `eurPer100Usd` sets the conversion; `budget`
  caps a project. Prefer a cheaper model for repetitive work (`lightModel`, `executorModel`).
- Effort: `/effort` raises or lowers the reasoning effort; keep it low by default.
- A skill is injected by its core, not its whole body, when a phase serves it: keep cores short.
- Settings: `context`, `budget`, `strongModel`, `lightModel`; see `generated/settings.md`.
