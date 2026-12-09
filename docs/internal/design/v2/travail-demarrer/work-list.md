# Work: list / Travail : liste

Page: `work-list.html` (EN), `work-list.fr.html` (FR)

## What it is for
The daily screen. One flat list grouped by what the person has to do about it, with the item that needs them first. Fast to scan, no columns, no filters to build.

## Shown by default
Title and subtitle (project, counts), view switch List / Board / Timeline, four ready-made views as chips (All, Mine, Blocked, This week), the quick-add line, items grouped: Your turn, In progress, Ready to review, Blocked, Next, Ideas, Delivered (collapsed). Each row: status dot, title, milestone, who, date.

## Hidden (one tap or key away)
Delivered items (one tap), filters beyond the four views (Filter button, desktop), the item panel (click a row), keyboard help. No priority, label, estimate or assignee columns.

## Words
| EN | FR |
|---|---|
| Work | Travail |
| Your turn | À toi |
| In progress | En cours |
| Ready to review | À relire |
| Blocked | Bloqué |
| Next | À venir |
| Ideas | Idées |
| Delivered | Livré |
| All / Mine / Blocked / This week | Tout / À moi / Bloqué / Cette semaine |
| Add an item… | Ajouter un élément… |

## Interactions
- Click or Enter on a row: opens the item panel (work-item).
- C or the dashed line: quick add; type a sentence, Enter, the agent writes the details.
- J / K move, Enter opens, X selects (desktop).
- Group header of Delivered: Show / Hide.
- Everything here is also doable from “Tell me” (e.g. “show what is blocked”).

## States
- normal
- empty (see empty-states gallery for the wording)
- loading: skeleton rows or cards, no spinner
- error: one box, what is safe, one Try again button
- long: a 150-character French/English title is cut with an ellipsis in rows and wraps in the panel

## Measured: visible controls
- Mobile (390 px): **5** — tab bar, view switch, view chips, quick add, Tell me bar
- Desktop (1440 px): **7** — rail navigation, view switch, view chips, Filter, quick add, Tell me bar, Search
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
