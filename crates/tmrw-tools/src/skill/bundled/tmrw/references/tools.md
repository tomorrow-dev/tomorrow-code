# Tools of a session

Names as the `tools` list of the `system/init` line gives them; a test keeps this page complete.

- `Read`, `Grep`, `Glob`: read and search files; prefer them to `cat` and `grep` in `Bash`.
- `Edit`, `Write`, `NotebookEdit`: change files and notebooks.
- `Bash`: a shell command in the sandbox; `Monitor` follows a long one; `TaskStop` ends a background task.
- `WebFetch`: read a web page.
- `Skill`: load a skill by name; `ToolSearch`: load deferred tools by name or keyword.
- `Task`: start a sub-agent; `SendMessage` and `ListAgents` talk to and list agents;
  `TeamCreate` and `TeamDelete` run a team.
- `CronCreate`, `CronDelete`, `CronList`: schedule prompts in the session.
- `EnterWorktree`, `ExitWorktree`: work in an isolated checkout.
- `GetGoal`: read the goal of the session.
- `PushNotification`: notify the person.
- `Artifact`: publish a page. `Ticket`: the tracked ticket (read, ask, answer, split).
- `Verify`: run the project's proofs. `Review`: cold review of the diff; `ReportFindings` reports its
  findings as a typed list.
- `Workflow`: run a workflow script of agents.
- `AskUserQuestion`: ask the person structured questions.
