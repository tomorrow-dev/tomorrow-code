# Work: triage of ideas / Travail : tri des idées

Page: `work-triage.html` (EN), `work-triage.fr.html` (FR)

## What it is for
The agent proposes ideas as it works. Triage handles them one at a time in under a minute instead of letting a backlog pile up.

## Shown by default
One idea card: its origin, title, why in one sentence, what happens in each case (“If you add it / If you skip it”), three actions. The other ideas are folded under “3 more ideas”.

## Hidden (one tap or key away)
The three other ideas, the full evidence (links to emails and sessions), editing the title before adding.

## Words
| EN | FR |
|---|---|
| Ideas to look at | Idées à regarder |
| Add to Next / Not now / Never | Ajouter à À venir / Pas maintenant / Jamais |
| If you add it: … / If you skip it: … | Si tu l’ajoutes : … / Si tu l’ignores : … |
| All clear | Tout est vu |
| 3 more ideas | 3 autres idées |

## Interactions
- A, L, X on desktop: add, later, never; the next idea slides in.
- Not now: comes back in a week. Never: the agent will not suggest it again.
- Done with all: the All clear state.

## States
- normal
- empty: All clear
- loading
- error
- long: the idea title wraps on three lines

## Measured: visible controls
- Mobile (390 px): **5** — tab bar, Add to Next, Not now, Never, 3 more fold (the Tell me bar is hidden on mobile here to stay at 5)
- Desktop (1440 px): **6** — rail navigation, three actions, fold, Tell me bar, Search
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
