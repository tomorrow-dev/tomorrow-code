# First launch 3: first win / Premier lancement 3 : première victoire

Page: `start-3-first-win.html`, `start-3-first-win.fr.html`

## What it is for
Within about 5 minutes the first item is delivered, with proof: before/after screenshots and a small celebration. This is the moment that makes the person come back.

## Shown by default
A check seal, “Your first step is done”, how long it took, the delivered item, before and after screenshots side by side, “Open it” and “Next: …”.

## Hidden (one tap or key away)
The agent’s steps, the code diff, the session (all reachable from Open it).

## Words
| EN | FR |
|---|---|
| Your first step is done | Ta première étape est faite |
| It took 4 minutes. Here’s the before and after. | Ça a pris 4 minutes. Voici l’avant et l’après. |
| Before / After | Avant / Après |
| Open it | L’ouvrir |
| Next: product pages | Suite : les fiches produit |

## Interactions
- Open it: opens the real page in a new tab.
- Next: starts the second item of the plan.
- Celebration: a few confetti pieces fall once (about 3 s), none if reduced motion is set.

## States
- normal
- loading: three-line progress while the page is built and photographed
- error: page created but screenshots failed, Open it still works
- long: a long item title wraps

## Measured: visible controls
- Mobile (390 px): **2** — Open it, Next = 2 (screenshots are content)
- Desktop (1440 px): **2** — Open it, Next
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
