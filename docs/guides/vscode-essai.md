# Try tmrw in VS Code (5 minutes)

tmrw does not ship its own VS Code extension, so there is no `.vsix` to build. It serves as the **process wrapper** of Anthropic's Claude Code extension: the extension starts `<wrapper> <path of claude> <arguments>` and speaks `stream-json` over stdio; tmrw drops the `claude` path and answers as `claude` would. Nothing to package: install the extension from the marketplace (or `code --install-extension anthropic.claude-code`), then point its setting at the `tmrw` binary.

## Before you start

- `tmrw --version` works and `tmrw doctor` is green (you are signed in: `tmrw login`).
- VS Code with the Claude Code extension installed.
- A small git repository to open, with a `README.md`.

## The five steps

1. **Point the extension at tmrw (1 min).** Open Settings, search for `claudeProcessWrapper` ("Claude Code: Claude Process Wrapper"), and set it to the absolute path of the binary, for example `/home/you/.local/bin/tmrw` (`which tmrw`). It is a machine-scoped setting: set it in the user settings (`settings.json`: `"claudeCode.claudeProcessWrapper": "/home/you/.local/bin/tmrw"`). Reload the window.
   *You should see:* nothing yet; the setting is saved and the window reloads without error.

2. **Open the panel and send a prompt (1 min).** Open the repository folder, open the Claude panel (the spark icon in the editor toolbar), and send: `read README.md and propose one more line`.
   *You should see:* the panel streams an answer in the usual Claude Code layout, with a "Read README.md" tool step, and no "failed to start" or "process exited" message.

3. **Accept a diff in the editor (1 min).** Let the proposal turn into an edit.
   *You should see:* VS Code opens a diff of `README.md` in the editor with the added line; accepting it writes the file, rejecting it leaves it untouched.

4. **Share a selection and a mention (1 min).** Select three lines of a file and ask: `what does the selection do?`. Then type `@README.md` in a prompt.
   *You should see:* the answer talks about those three lines (the selection reached the session), and the `@` menu lists files and inserts the mention.

5. **Check that it really was tmrw (1 min).** In a terminal run `tmrw agents`, then open the web client with `tmrw web` and look at Sessions.
   *You should see:* the session of the panel in the list (interactive, in the folder you opened), with the prompt and its tool steps in the journal. Run `tmrw export <session id> --format md` if you want the transcript.

## What to report

For each step: works, works with a flaw (say which), or fails (copy the message and the output of `tmrw doctor`). Attach a screenshot of the diff of step 3 and the session of step 5. The parity row "VS Code extension and derivatives" in `docs/internal/parity.md` stays "à faire" until this trial is done; after a pass it becomes "fait".
