export const meta = {
  name: 'item',
  description: 'Implement an item, verify it, review it cold, fix what the review finds',
  phases: ['Implement', 'Verify', 'Review', 'Fix'],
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
return verdict.ok ? 'reviewed' : 'fixed'
