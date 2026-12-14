export const meta = {
  name: 'item',
  description: 'Implement an item, review its diff once, fix what blocks; the engine runs the checks',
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
// The card of the step, its criteria and its ticket once: what Review, Fix and Show read.
const brief = args.brief || args.task
// The launcher adds the diff of the step since `base` to the prompt of the agents that read it.
const diff = args.base ? { diff: args.base } : {}

// A step taken up again after a red proof or a red check: its work is in this worktree, Fix takes
// up what failed instead of implementing the step again, then the review reads its diff.
const fixing = !!args.fix
if (fixing) {
  await phase('Fix', () =>
    agent({
      prompt:
        'This step was already worked on in this worktree: its diff is below. The engine found it ' +
        'not ready; what failed, with its output:\n\n' +
        args.fix +
        '\n\nDo not start over: fix what failed, run the commands that failed until they pass, ' +
        'commit and stop. ' +
        engine +
        '\n\n' +
        brief,
      ...build,
      ...diff,
    }),
  )
}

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
if (!fixing) await phase('Implement', () => agent({ prompt: args.task + learn, ...build, ...diff }))
// One review of the diff, by severity: only what blocks goes to Fix, the notes go to the report.
let verdict
try {
  verdict = await phase('Review', () =>
    agent({
      prompt:
        'Review the diff of this step, below, against its card, with fresh eyes, without ' +
        'changing anything. Do not build nor run the tests: the engine runs them after you. Sort ' +
        'what you find. `blocking`: only what makes the step wrong or unsafe to merge (a bug, a ' +
        'criterion not met, a broken behaviour, a security or data risk, new logic without a ' +
        'test). `notes`: everything else (naming, style, a simplification, a nice-to-have): they ' +
        'are reported, not fixed. Each entry names the file and the line and says what to change.' +
        '\n\n' +
        brief,
      ...review,
      ...diff,
      schema: {
        type: 'object',
        properties: {
          blocking: { type: 'array', items: { type: 'string' } },
          notes: { type: 'array', items: { type: 'string' } },
        },
        required: ['blocking', 'notes'],
      },
    }),
  )
} catch (e) {
  // A review that gives no answer blocks nothing: the engine still runs the proofs after.
  verdict = { blocking: [], notes: ['The review gave no answer: ' + e] }
}
const blocking = (verdict && verdict.blocking) || []
const notes = (verdict && verdict.notes) || []
if (blocking.length > 0) {
  await phase('Fix', () =>
    agent({
      prompt:
        'A review of the diff below found these blocking problems; fix each one, run what proves the ' +
        'fix, commit and stop. ' +
        engine +
        '\n- ' +
        blocking.join('\n- ') +
        '\n\n' +
        brief,
      ...build,
      ...diff,
    }),
  )
}
const report =
  (fixing ? 'fixed what the engine found, ' : '') +
  (blocking.length > 0 ? 'fixed ' + blocking.length + ' blocking problem(s)' : 'reviewed') +
  (notes.length > 0 ? '\nNotes of the review, not fixed:\n- ' + notes.join('\n- ') : '')
// The capture only for an item that changes a screen, once: its first attempt took it.
if (fixing || args.light || !args.visual) return report
const proof = args.proof || '.tmrw/proofs/item'
// A machine without a browser cannot take the captures: Show is skipped, the engine notes it in
// the report of the step and does not require the visual proof.
if (args.browser === false) return report
const shots =
  'Take the captures with `tmrw capture <local address> --out ' + proof + '`: one command, ' +
  'desktop.png (1440 px), mobile.png (390 px) and dark.png, whole page, once the network is idle; ' +
  'start the dev server in the same Bash command (it is waited for up to a minute), and say the ' +
  'errors of the console it prints in your answer. If the change is on a screen, also capture it as it was on ' +
  'main and as it is now with `--out ' + proof + '/before.png` and `--out ' + proof + '/after.png`. ' +
  'If `tmrw capture` fails, say so and go on: the engine takes the captures of the proof ' +
  'itself once the step ends, and stops it with the cause when it cannot. '
try {
  await phase('Show', () =>
    agent({
      prompt:
        'Use the `run` skill to launch the app of this worktree and show what this item changed. ' +
        shots +
        'Write in ' + proof + '/result.md the link to test (the local address, or the preview ' +
        'if there is one) then one plain sentence of what the person will see, without technical ' +
        'words. If nothing can be seen, write only the sentence of result. Do not commit these files: the engine commits them once the proofs are green. Stop.\n\n' +
        brief,
      ...show,
    }),
  )
} catch (e) {
  // The proof of the result is a bonus: its failure never fails the item.
}
return report
