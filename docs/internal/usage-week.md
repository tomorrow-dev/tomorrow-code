# Semaine d'usage exclusif (B1)

Démarre au signal « Bascule B1 prête, démarre la semaine d'usage exclusif ? » (3 jours de garde verte, voir
`docs/internal/guard-log.md`). Pendant 7 jours, tmrw est le seul harnais utilisé, pour tout le travail : aucun retour à
Claude Code, Codex ou OpenCode. Chaque accroc se consigne ici le jour même, une ligne par retour ; un blocage qui
oblige à quitter tmrw remet la semaine à zéro.

- Début : (date du « oui » dans l'inbox)
- Fin prévue : début + 7 jours
- Garde verte au début : (jours, commit)

## Retours

| Date | Où (TUI, web, daemon, Telegram, autre) | Ce qui s'est passé | Gravité | Fiche |
| --- | --- | --- | --- | --- |
| | | | | |

Gravité : `bloquant` (on a dû quitter tmrw : la semaine repart), `gênant` (contourné), `détail`.
Fiche : l'élément `.tmrw/backlog` ouvert pour le corriger (`tmrw backlog add`).

## Clôture

- Retours bloquants ouverts : 0 attendu
- Retours gênants sans fiche : 0 attendu
- Décision : bascule faite (voir `docs/internal/b1-bascule.md`) ou semaine prolongée, avec la date.
