---
name: roadmap
description: "Propose the roadmap of a project the first time it is opened, from its repository (README, TODO files, TODO and FIXME comments, open issues, failing tests, dependencies), with a short interview when the repository says too little. Nothing starts before the person validates. Use it when the project has no `.tmrw/backlog` yet, or when asked to propose or redo a roadmap."
---

# Propose a roadmap

Nothing in the project starts before the person says yes: everything written here is `proposed`,
and the pilot never takes a `proposed` item.

1. Run `tmrw backlog propose`. It shows what the repository gives (README and TODO boxes,
   `TODO`/`FIXME` comments, open issues) and writes nothing.
2. Look at what it misses and add it by hand: run the tests of the project once and note the
   failing ones, read the manifest for outdated or abandoned dependencies. Keep a short list.
3. If the repository gives nothing, or the list does not say what matters, ask at most 3 short
   questions in plain words: what is the project for, what should be delivered first, what must
   never be touched. Do not ask what the files already answer.
4. Show the proposal as milestones (`now`, `next`, `later`) with a few items each, and ask the
   person to confirm.
5. On a yes, run `tmrw backlog propose --write` (add `--goal "..."` when the answer to the
   interview is the only source), or write the files by hand following the `backlog` skill with
   `status: proposed`, then `tmrw backlog check`. The person accepts an item by moving it from
   Proposed to To do in the Kanban view.

A project that already has a backlog or a roadmap is left alone: say so and stop.
