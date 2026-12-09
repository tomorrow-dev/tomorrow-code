# Work: timeline / Travail : frise

Page: `work-timeline.html` (EN), `work-timeline.fr.html` (FR)

## What it is for
See dates at a glance: milestones with the person’s date and the forecast, and the items that lead there. On a phone it becomes three milestone cards, since a Gantt does not fit 390 px.

## Shown by default
Desktop: 14 weeks, one row per milestone (diamond for the date, hollow diamond when the forecast differs), item bars coloured by status, a red line for today. Mobile: one card per milestone with progress bar, date, forecast and its items.

## Hidden (one tap or key away)
Zoom, dependencies, dragging bars to change dates (desktop only), the legend (shown under the chart).

## Words
| EN | FR |
|---|---|
| Timeline | Frise |
| Your date / Forecast / Today | Ta date / Prévision / Aujourd’hui |
| On track / At risk | Dans les temps / À risque |
| Add a milestone | Ajouter un jalon |

## Interactions
- Click a milestone: opens the milestone page (work-milestones).
- Click a bar: opens the item panel.
- Mobile: tap a card to expand its items.

## States
- normal
- empty (see empty-states gallery for the wording)
- loading: skeleton rows or cards, no spinner
- error: one box, what is safe, one Try again button
- long: a 150-character French/English title is cut with an ellipsis in rows and wraps in the panel

## Measured: visible controls
- Mobile (390 px): **3** — tab bar, view switch, Tell me bar
- Desktop (1440 px): **5** — rail navigation, view switch, Filter, Tell me bar, Search
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
