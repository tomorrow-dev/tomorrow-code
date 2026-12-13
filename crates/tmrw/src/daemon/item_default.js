export const meta = {
  name: 'item',
  description: 'Implement an item, review it cold, fix what the review finds; the engine runs the checks',
  phases: ['Implement', 'Review', 'Fix', 'Show'],
}

// Implement and Fix write the code on the build model; the review and the show of the result
// run on the light one. A script started before the phases had models runs them all on `model`.
const build = { model: args.model, effort: args.effort }
const review = args.review || build
const show = args.show || build
const engine =
  'The engine runs the proofs of the criteria and the required checks once you stop, and sends ' +
  'back what fails with its output: run only what proves the change you make.'
// The lessons are proposed by the agent that implements, in its own session: no session of its own.
const learn = args.light
  ? ''
  : '\n\nBefore you stop, did this item teach a procedure worth keeping for the next ones (a ' +
    'command sequence, a trap, a convention that took several tries)? Propose 0 to 2 skills, no ' +
    'more, only if they would save real work. Write each as .tmrw/skills-proposed/<name>/SKILL.md ' +
    '(name in lowercase and dashes, frontmatter with `name` and a one-line `description`, then ' +
    'short steps). Never edit a skill that already exists in .tmrw/skills or elsewhere. If ' +
    'nothing is worth keeping, write nothing. Do not commit these: the engine commits them once ' +
    'the proofs are green.'
// No agent verifies: the engine runs the checks once the script ends, and a red one comes back
// to a Fix with its output.
await phase('Implement', () => agent({ prompt: args.task + learn, ...build }))
const verdict = await phase('Review', () =>
  agent({
    prompt:
      'Review the changes of this branch against the task below with fresh eyes, without ' +
      'changing anything. Say whether it is ready to merge and list each problem.\n\n' +
      args.task,
    ...review,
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
        'A cold review found these problems; fix them, run what proves the fix, commit and stop. ' +
        engine +
        '\n- ' +
        verdict.problems.join('\n- '),
      ...build,
    }),
  )
}
// The capture only for an item that changes a screen.
if (args.light || !args.visual) return verdict.ok ? 'reviewed' : 'fixed'
const proof = args.proof || '.tmrw/proofs/item'
// A machine without a browser cannot take the captures: Show is skipped, the engine notes it in
// the report of the step and does not require the visual proof.
if (args.browser === false) return verdict.ok ? 'reviewed' : 'fixed'
const shots =
  'Take the captures with `tmrw capture <local address> --out ' + proof + '`: one command, ' +
  'desktop.png (1440 px), mobile.png (390 px) and dark.png, whole page, once the network is idle; ' +
  'start the dev server in the same Bash command (it is waited for up to a minute), and say the ' +
  'errors of the console it prints in your answer. If the change is on a screen, also capture it as it was on ' +
  'main and as it is now with `--out ' + proof + '/before.png` and `--out ' + proof + '/after.png`. ' +
  'If `tmrw capture` exits with code 3 (no browser), create the empty file ' + proof +
  '/no-capture instead and go on: a missing capture never fails this step. '
try {
  await phase('Show', () =>
    agent({
      prompt:
        'Use the `run` skill to launch the app of this worktree and show what this item changed. ' +
        shots +
        'Write in ' + proof + '/result.md the link to test (the local address, or the preview ' +
        'if there is one) then one plain sentence of what the person will see, without technical ' +
        'words. If nothing can be seen, write only the sentence of result. Do not commit these files: the engine commits them once the proofs are green. Stop.\n\n' +
        args.task,
      ...show,
    }),
  )
} catch (e) {
  // The proof of the result is a bonus: its failure never fails the item.
}
return verdict.ok ? 'reviewed' : 'fixed'
