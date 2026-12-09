export const meta = {
  name: 'item',
  description: 'Implement an item, verify it, review it cold, fix what the review finds',
  phases: ['Implement', 'Verify', 'Review', 'Fix', 'Show', 'Learn'],
}

const model = args.model
await phase('Implement', () => agent({ prompt: args.task, model }))
await phase('Verify', () =>
  agent({
    prompt:
      "Run the project's checks on the work just done in this worktree. Fix what they show, " +
      'commit, and stop when they are green.',
    model,
  }),
)
const verdict = await phase('Review', () =>
  agent({
    prompt:
      'Review the changes of this branch against the task below with fresh eyes, without ' +
      'changing anything. Say whether it is ready to merge and list each problem.\n\n' +
      args.task,
    model,
    schema: {
      type: 'object',
      properties: { ok: { type: 'boolean' }, problems: { type: 'array', items: { type: 'string' } } },
      required: ['ok', 'problems'],
    },
  }),
)
if (!verdict.ok) {
  await phase('Fix', () =>
    agent({
      prompt:
        'A cold review found these problems; fix them, run the checks, commit and stop.\n- ' +
        verdict.problems.join('\n- '),
      model,
    }),
  )
}
if (args.light) return verdict.ok ? 'reviewed' : 'fixed'
const proof = args.proof || '.tmrw/proofs/item'
await phase('Show', () =>
  agent({
    prompt:
      'Use the `run` skill to launch the app of this worktree and show what this item changed. ' +
      'If the change is on a screen, take a screenshot of the screen as it was on main (before) ' +
      'and as it is now (after), save them as ' + proof + '/before.png and ' + proof + '/after.png, ' +
      'and write in ' + proof + '/result.md the link to test (the local address, or the preview ' +
      'if there is one) then one plain sentence of what the person will see, without technical ' +
      'words. If nothing can be seen, write only the sentence of result. Do not commit these files: the engine commits them once the proofs are green. Stop.\n\n' +
      args.task,
    model,
  }),
)
await phase('Learn', () =>
  agent({
    prompt:
      'Did this item teach a procedure worth keeping for the next ones (a command sequence, a ' +
      'trap, a convention that took several tries)? Propose 0 to 2 skills, no more, only if ' +
      'they would save real work. Write each as .tmrw/skills-proposed/<name>/SKILL.md (name in ' +
      'lowercase and dashes, frontmatter with `name` and a one-line `description`, then short ' +
      'steps). Never edit a skill that already exists in .tmrw/skills or elsewhere: the person ' +
      'accepts or rejects each proposal. If nothing is worth keeping, write nothing. Do not commit: ' +
      'the engine commits these files once the proofs are green. Stop.\n\n' +
      args.task,
    model,
  }),
)
return verdict.ok ? 'reviewed' : 'fixed'
