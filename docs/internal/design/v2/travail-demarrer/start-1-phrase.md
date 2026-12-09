# First launch 1: your idea / Premier lancement 1 : ton idée

Page: `start-1-phrase.html` (EN), `start-1-phrase.fr.html` (FR)

## What it is for
The very first screen. One sentence is all the person has to write; everything else (stack, folder, first items) is decided by the product. Replaces any setup form.

## Shown by default
A question, one text box, three example sentences as chips, one primary button, one quiet link to import an existing project. Nothing else (no menu, no tour, no settings).

## Hidden (one tap or key away)
Provider/account choice (asked later only if missing), stack, folder name, project settings. All of it appears in step 2 as a plan to accept or change.

## Words
| EN | FR |
|---|---|
| What do you want to make? | Qu’est-ce que tu veux créer ? |
| Say it in one sentence. I’ll take it from there. | Dis-le en une phrase. Je m’occupe du reste. |
| Start | C’est parti |
| I already have a project — import it | J’ai déjà un projet — l’importer |

## Interactions
- Tap an example chip: it fills the box (does not submit).
- Enter or Start: goes to step 2 with a plan.
- Import link: goes to the import screen.

## States
- normal: sentence filled in
- empty: blank field with an example placeholder
- loading: button turns into a spinner, “Thinking about your idea…”
- error: assistant unreachable, the sentence is kept, Try again
- long: a three-line sentence wraps, nothing overflows

## Measured: visible controls
- Mobile (390 px): **4** — text box, example chips (1 group), Start, import link = 4
- Desktop (1440 px): **4** — same as mobile; no rail during first launch
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
