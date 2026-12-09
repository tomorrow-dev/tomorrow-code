# Empty, loading and error states / États vides, chargement et erreur

Page: `empty-states.html`, `empty-states.fr.html`

## What it is for
One reference for what every empty place says and does, so that no screen ever shows a blank area or “No data”.

## Shown by default
Nine empty states (work list, board, timeline and milestones, triage, delivery, activity, search, Blocked view, offline), then loading, error and very long text samples.

## Hidden (one tap or key away)
Nothing; this is a gallery.

## Words
| EN | FR |
|---|---|
| Nothing to do yet | Rien à faire pour l’instant |
| All clear | Tout est vu |
| Nothing to review | Rien à relire |
| No news yet | Pas encore de nouvelles |
| You’re offline | Tu es hors connexion |
| Try again | Réessayer |

## Interactions
- Each empty state has at most one action, and it is the thing that fills the place.
- Good-news states (All clear, Nothing is blocked) have no button.

## States
- Empty states (9)
- loading: skeleton, no spinner for lists
- error: what happened, what is safe, one button
- long: ellipsis in rows

## Measured: visible controls
- Mobile (390 px): **0** — gallery, not a product screen
- Desktop (1440 px): **0** — gallery, not a product screen
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
