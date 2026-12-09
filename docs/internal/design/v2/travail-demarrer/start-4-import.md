# Import a project / Importer un projet

Page: `start-4-import.html`, `start-4-import.fr.html`

## What it is for
For people who already have a folder or a repo. Same promise as the sentence: read it, understand it, propose a to-do list. Read only until the plan is accepted.

## Shown by default
Up to three detected folders with the most recent preselected, one primary button naming the project, two quiet alternatives (GitHub link, other folder).

## Hidden (one tap or key away)
File counts per language, ignored folders, the exact scan log.

## Words
| EN | FR |
|---|---|
| Bring in a project | Importer un projet |
| I only read them; I change nothing yet. | Je ne fais que les lire ; je ne change rien pour l’instant. |
| Paste a GitHub link | Coller un lien GitHub |
| Pick another folder | Choisir un autre dossier |
| Reading plantes-et-cie… | Je lis plantes-et-cie… |

## Interactions
- Pick a row, then Import: scanning, then the plan screen (step 2) with items drawn from what is missing.
- No project found: the empty state asks for a folder or a link.

## States
- normal: three folders found
- empty: nothing found
- loading: three scan steps with a progress bar
- error: permission denied, pick another folder
- long: very long folder name and path are cut with an ellipsis

## Measured: visible controls
- Mobile (390 px): **5** — folder list (1 group), Import, GitHub link, other folder, Back = 5
- Desktop (1440 px): **5** — same
- Counting rule: a group of exclusive choices (tabs, chip row, segmented switch) counts as 1 control; content (rows, cards, text) is not a control; the “Tell me” bar counts as 1. Budget: 5 mobile / 8 desktop.
