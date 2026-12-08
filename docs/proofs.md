# Proofs

What Tomorrow Code claims, with the numbers behind it. This page is rewritten by the nightly guard
(`bench/proofs.sh`) after the full test suite is green, so it never describes a build that failed.
Measured on commit `cd8b3684`.

## Compatibility with what you bring from Claude Code

The suites replay the protocol of Claude Code: real hook inputs recorded from Claude Code, skills (frontmatter,
arguments, plugin skills), and plugins (manifest, marketplace, install, hooks and skills shipped by a plugin).

| Corpus | Passing | Rate |
| --- | --- | --- |
| Hooks | not run | |
| Skills | not run | |
| Plugins | not run | |

Line-by-line parity with Claude Code, Codex and the other harnesses: 396 lines done,
19 to do (`docs/internal/parity.md`).

## Performance

Measured by `bench/perf.sh` on a fixed load (50 sessions, up to 10,000 turns of history). The guard fails when a
target is missed or when instructions retired, memory or allocations regress by more than 5 %.

| Measure | Now | Target |
| --- | --- | --- |
| First input of `tmrw -p` | 3.1 ms | 50 ms |
| Private memory of a session at rest | 0.06 MiB | 10 MiB |
| Memory of a session at 10,000 turns | 0.91 MiB | 25 MiB |
| First response, 50 sessions at once (p95) | 148 ms | n/a |
| Daemon, memory per background session | 3.80 MiB | 10 MiB |
| Web client, JS payload | 86 KiB | n/a |

## Clean console

Every page of the web client runs against a fake daemon in headless Chrome, and the run fails on any console
message, exception, 4xx/5xx response or lost request.

Last run: not run.
