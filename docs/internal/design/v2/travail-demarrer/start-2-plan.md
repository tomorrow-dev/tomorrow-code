# First launch 2: the plan / Premier lancement 2 : le plan

Page: `start-2-plan.html`, `start-2-plan.fr.html`

## What it is for
Turn the sentence into a concrete, reversible proposal: what gets built, where it lives, the first 5 steps. The person only has to say yes.

## Shown by default
One card in three sections (what I’d build in plain words, folder, first 5 steps with times, all pre-checked), then “Looks good” and a quiet “Change something”.

## Hidden (one tap or key away)
Technical stack (one disclosure “Technical details”), folder picker (behind “Change”), reordering of steps (behind “Change something”).

## Words
| EN | FR |
|---|---|
| Here’s my plan | Voilà mon plan |
| What I’d build | Ce que je construirais |
| Where it lives | Où ça vit |
| The first 5 steps | Les 5 premières étapes |
| Looks good — start with step 1 | C’est bon — commencer par l’étape 1 |
| Change something | Modifier quelque chose |
| Technical details | Détails techniques |

## Interactions
- Uncheck a step to drop it; the time estimates update.
- Looks good: creates the folder, adds the 5 items to Work, starts step 1 and goes to step 3.
- Change something: returns to the sentence (kept) or opens the step list for editing.

## States
- normal: plan with 5 steps
- loading: skeleton card, “Drawing up a plan…”
- error: plan failed, “the problem is on my side”, Try again / Edit my sentence
- long: a very long step title wraps on two lines

## Measured: visible controls
- Mobile (390 px): **5** — technical details, Change (folder), step checks (1 group), Looks good, Change something = 5
- Desktop (1440 px): **5** — same
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
