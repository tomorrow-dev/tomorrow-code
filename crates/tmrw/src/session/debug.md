# Debug this session

Debug logging is now on for this session. The debug log is at `{log}`; events logged before this command may be missing if it was off.

Issue: {issue}

Using only the Read, Grep and Glob tools:

1. Read the end of the debug log, and grep it for `ERROR`, `WARN` and the words of the issue.
2. Look at the settings files the session reads (`~/.config/tmrw/tmrw.jsonc`, `.tmrw/tmrw.jsonc`, `.tmrw/tmrw.local.jsonc`, and the files of Claude Code, which are only read) when the log points at them.
3. Explain what you found in plain words, then suggest concrete fixes or next steps. If the log does not show the cause, say what to reproduce now that logging is on.
