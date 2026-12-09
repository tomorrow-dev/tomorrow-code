# Delivery: review and merge / Livraison : relire et fusionner

Page: `delivery.html` (EN), `delivery.fr.html` (FR)

## What it is for
Review and merge a finished piece of work from a phone, in under a minute, without reading code. Replaces the pull-request page.

## Shown by default
Status pill, title, one sentence of summary, before/after screenshots, “What changed” in three short lines, “Is it safe?” (tests, areas touched, preview, clashes), then Merge and Send back with what each one does. On a phone the two buttons are a fixed bar at the bottom.

## Hidden (one tap or key away)
The list of files and line counts (“See the details”), the diff, the commit list, the CI log.

## Words
| EN | FR |
|---|---|
| Delivery 1 of 3 | Livraison 1 sur 3 |
| Ready to merge / Needs attention | Prêt à fusionner / À corriger |
| Merge | Fusionner |
| Send back | Renvoyer |
| Is it safe? | C’est sûr ? |
| Before / After | Avant / Après |
| Fix it for me | Corrige-le pour moi |

## Interactions
- Merge: goes live in about 2 minutes; a toast offers Undo for 24 hours.
- Send back: asks for one line of comment (optional), the agent tries again, nothing goes live.
- Chevrons: previous / next delivery.
- Error (conflict): Merge is replaced by Fix it for me, the agent combines the two changes and comes back.

## States
- normal
- empty: nothing to review
- loading: skeleton
- error: conflict with another delivery, Fix it for me
- long: long title and a long summary wrap, screenshots stay

## Measured: visible controls
- Mobile (390 px): **4** — previous / next, details fold, Send back, Merge (the global bar is hidden so the action bar stands alone)
- Desktop (1440 px): **7** — rail navigation, previous / next, details fold, Merge, Send back, Tell me bar, Search
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
