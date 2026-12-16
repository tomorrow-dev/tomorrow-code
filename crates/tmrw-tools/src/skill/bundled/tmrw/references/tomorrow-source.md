# Tomorrow Source

- A Tomorrow Source workspace is an isolated checkout of a project on a build host, one per agent,
  with a warm build cache shared between them. Files are edited through a mount; builds and tests
  run on the host.
- Stay in the workspace you were given. Integrate through the workspace tool (rebase, verify, move
  `main`), not by pushing by hand; fix a conflict or a red check in the workspace and integrate again.
- Run `tmrw` only where the project says it runs; build hosts only compile.
