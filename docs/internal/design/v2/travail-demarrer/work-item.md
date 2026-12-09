# Work: item panel / Travail : fiche d’élément

Page: `work-item.html` (EN), `work-item.fr.html` (FR)

## What it is for
Everything about one item without leaving the list: where it stands, what the agent did in plain sentences, and the decision it is waiting for, with the consequences spelled out.

## Shown by default
Title, four properties (Status, Who, Milestone, Expected), the decision card if one is open (recommended option preselected, “If you accept / If you refuse”), “What’s happened” in sentences (not tool names), a comment line.

## Hidden (one tap or key away)
Description, files touched, sessions and the raw log under “Details, files and sessions”. Priority, labels and estimate do not exist.

## Words
| EN | FR |
|---|---|
| Your turn | À toi |
| What’s happened | Ce qui s’est passé |
| If you accept: … / If you refuse: … | Si tu acceptes : … / Si tu refuses : … |
| OK / Later | OK / Plus tard |
| Details, files and sessions | Détails, fichiers et sessions |
| Comment or ask something… | Commenter ou poser une question… |

## Interactions
- Desktop: a 460 px panel on the right, the list stays visible and keeps its place; Esc closes. Mobile: a full-height sheet over the list with a grab bar; swipe down closes.
- OK applies the preselected option; tapping the other option selects it first.
- The comment line is the contextual “Tell me”; the global bar is hidden here.
- Status is a menu: Next, In progress, Blocked, Delivered.

## States
- normal
- empty: an idea that has not started yet, with Start this item
- loading: skeleton lines
- error: activity could not load, item still shown
- long: a very long title wraps in the panel, a long sentence wraps in the feed

## Measured: visible controls
- Mobile (390 px): **5** — Close, Status, decision (OK / Later), comment line, Details fold
- Desktop (1440 px): **8** — rail, view switch, Filter (list side), Close, Status, decision, comment line, Details fold
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
