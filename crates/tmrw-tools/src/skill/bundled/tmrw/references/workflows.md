# Workflows, batches, schedules

- `tmrw workflow <script>` runs a script that spawns agents in parallel or in sequence; the
  `workflow-authoring` skill is the reference to write one. Use it for long work, wide fan-out or
  work that must survive the session.
- `tmrw batch` applies one instruction to many targets.
- `tmrw schedule add|list|rm|run` runs a prompt on a cron; `tmrw trigger` fires one by hand;
  `tmrw queue` shows what waits.
- The `loop` skill repeats a prompt on an interval inside a session.
- Wait for a background command by its notification; never poll for a process by pattern.
