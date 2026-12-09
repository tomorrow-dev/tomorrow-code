# Work: board / Travail : tableau

Page: `work-board.html` (EN), `work-board.fr.html` (FR)

## What it is for
The same items as columns, for people who think in flow. Columns are ordered by urgency so that what matters is first on a phone.

## Shown by default
Five columns: In progress (includes Your turn), Ready to review, Blocked, Next, Delivered. Cards show title, a badge only when it matters (Your turn, Blocked, Agent working), milestone and date.

## Hidden (one tap or key away)
Drag handles (drag a card to change its status, desktop), column menus, WIP limits. Ideas live in triage, not on the board.

## Words
| EN | FR |
|---|---|
| Board | Tableau |
| Agent working | L’agent travaille |
| Nothing here | Rien ici |

## Interactions
- Tap a card: opens the panel.
- Drag a card to another column (desktop); on mobile, open the panel and use Status.
- Swipe sideways on mobile: columns snap.

## States
- normal
- empty (see empty-states gallery for the wording)
- loading: skeleton rows or cards, no spinner
- error: one box, what is safe, one Try again button
- long: a 150-character French/English title is cut with an ellipsis in rows and wraps in the panel

## Measured: visible controls
- Mobile (390 px): **5** — tab bar, view switch, view chips, (cards are content), Tell me bar
- Desktop (1440 px): **6** — rail navigation, view switch, view chips, Filter, Tell me bar, Search
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
