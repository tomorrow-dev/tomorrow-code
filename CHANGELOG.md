# Changelog

Release notes for each version of Tomorrow Code live in
[GitHub Releases](https://github.com/tomorrow-dev/tomorrow-code/releases). This file explains the channels and lists
what `main` has gained since the last release notes were written.

## Channels

| Channel | What it gets | When |
| --- | --- | --- |
| `latest` | A signed nightly build of `main` | Every 3 hours, when `main` has moved and the full guard (format, clippy, tests) is green |
| `stable` | A signed stable release | At the close of each phase of the roadmap |

`tmrw` follows `latest` by default. Switch with the `autoUpdatesChannel` setting, or freeze a version with
`autoUpdates: false`.

## Unreleased

Since the first release, `v0.1.0-nightly.202612051353`:

- **One-line install:** `curl -fsSL https://raw.githubusercontent.com/tomorrow-dev/tomorrow-code/main/release/install.sh | sh`
  picks the build for your architecture, checks its minisign signature when `minisign` is installed, sets the channel
  or freezes a version, and installs the background service.
- **Automatic updates:** the installed background service checks its channel every hour, verifies the signature of
  the new release, and switches to it once no session is in the middle of a turn. It keeps the previous binary and
  rolls back a version that fails to start three times. `autoUpdates: false` or `DISABLE_AUTOUPDATER` freezes the
  version. In the web client, System > Maintenance shows the update state and checks now on demand.
- **`tmrw doctor`** says whether updates are automatic or frozen, and where the last check left them.
- **Nightly releases** are published only when the full guard passes on the commit.
- **Terminal and web stay in sync:** a permission, question or plan answered in the terminal leaves the web at once,
  and the other way round, in every open tab. Mode, model, effort and sandbox change live from either side and every
  client shows the same value; a change the terminal refuses says why on the web.
- **Sandbox off by default**, as in Claude Code. `--sandbox`, `--no-sandbox` and `TMRW_SANDBOX_ENABLED` set it for a
  run; `/sandbox mode` and the web switch turn it on or off in the running session, Bash and ACP executors included.
- **Keyboard as in Claude Code:** Ctrl+Backspace, Alt+Backspace, Ctrl+H and Ctrl+W delete a word, Alt+D the next one,
  Ctrl+U/Ctrl+K/Ctrl+Y cut and yank, word moves, Ctrl+Z suspends, Ctrl+T shows the task list (the team view moves to
  Ctrl+X Ctrl+T and `/team`), j/k and digits in numbered menus, `exit` or `quit` alone closes the session.
- **Mouse:** a selection copies itself on release (OSC 52, through tmux too), in the conversation and the input;
  double and triple click take a word and a line; a click places the cursor; no mouse capture on the main screen.
- **No silent failure:** every web request goes through one network module that shows the server's reason near the
  action, with Retry when it helps; long actions show their progress; the daemon logs every refused command.
- **New project:** the name is checked as you type (an existing folder offers to add it), names are ASCII, the default
  name is free, a failure leaves nothing behind, and the error shows in the dialog.
- **Live web without flicker:** updates merge into the page instead of replacing it, streaming text keeps its
  highlighting, a page that falls behind resumes where it was.
- **Long texts never overflow:** titles on two lines at most, capped buttons and chips, no unknown values on screen;
  `pnpm -C web/app e2e:overflow` checks every page at three widths with extreme data.
- **Skills in the web:** list (plugins included), edit with preview, install from git, a URL or a marketplace, copy or
  move between global and project; skills reload live in every open session.
- **Code view** follows the selected project and is hidden on All projects.
- **Calmer screens:** metadata moves to details, one accent for what waits for you, tool calls fold into one line, the
  terminal footer keeps mode, model, context and your status line.
- **`su - user`** finds the user's daemon; `tmrw doctor` reports an inherited environment.
