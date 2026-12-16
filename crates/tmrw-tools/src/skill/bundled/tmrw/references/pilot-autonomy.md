# The pilot and autonomy

- The pilot takes ready tickets of `.tmrw/backlog/` and runs one session per ticket, starting with
  the ticket sheet. `tmrw pilot`, `tmrw goal`, `tmrw autopilot on|off|status|next` drive it.
- The autonomy level of a project (`level` in the user file, never in a repository) sets the session
  permissions, the guard profile and whether a merge waits for the person. The three levels and
  their settings are in `docs/reference/autonomy-levels.md` of the repository.
- A decision the agent cannot take alone goes to the inbox (« À toi ») through `Ticket ask` or
  `AskUserQuestion`; the recommended option applies when the decision is reversible and the
  deadline passes.
- The pilot's pace follows the quota of the account, see `accounts-quotas.md`.
- Settings: `autopilot.*`, `level`, `merge`, `budget`, `boundary`, `inbox`, `maxConcurrent`; see
  `generated/settings.md`.
- A step ends with proofs (`Verify`), a review (`Review`) and, if the project asks, a preview of
  the dev server captured by the engine.
