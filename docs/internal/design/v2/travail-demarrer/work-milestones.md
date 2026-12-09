# Work: milestones and health / Travail : jalons et santé

Page: `work-milestones.html` (EN), `work-milestones.fr.html` (FR)

## What it is for
Answer “will I make my date?” in one look. Each milestone has a ring, a verdict in a sentence and a forecast; a simple burn-up shows why.

## Shown by default
Three milestone cards (ring with percent, name, “8 of 11 delivered”, On track / At risk pill, your date and expected date, one sentence by the agent), then the burn-up chart of the first milestone and three figures: speed, time per item, expected date.

## Hidden (one tap or key away)
Cycle-time distribution, velocity history, every milestone’s own chart (a tap on a card swaps the chart), the full health history.

## Words
| EN | FR |
|---|---|
| Milestones | Jalons |
| On track / At risk / Late | Dans les temps / À risque / En retard |
| Your date / expected | Ta date / prévu |
| items / week, per item | éléments / sem., par élément |
| Everything to do / Delivered | Tout ce qu’il y a à faire / Livré |

## Interactions
- Tap a card: the chart and numbers below switch to it.
- The verdict can propose a fix (“Dropping Loyalty card would save your date”): tapping it opens the item.
- + Milestone: asks for a name and a date, nothing else.

## States
- normal
- empty: no milestones
- loading: ring and line skeletons
- error: forecast not computable, dates safe
- long: a long milestone name wraps

## Measured: visible controls
- Mobile (390 px): **4** — tab bar, + Milestone, cards (1 group), Tell me bar
- Desktop (1440 px): **4** — rail navigation, + Milestone, cards (1 group), Tell me bar
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
