# Parité de ton avec Claude Code

Décision du 2026-12-09 (`decisions.md`) : le ton par défaut de tmrw vise un équivalent MESURÉ de Claude Code, avec notre
noyau de prompt (ADR 0015) et sans copier le texte de Claude Code.

## Méthode

Le banc (`tmrw bench`) rejoue les mêmes tâches du corpus sous chaque harnais (`tmrw`, `claude -p`) et lit le ton dans le
texte du flux (`crates/tmrw/src/bench/tone.rs`). Ce sont des heuristiques : elles comparent des harnais sur un même corpus,
elles ne jugent pas une réponse.

## Métriques

- `final_chars` : caractères de la réponse finale.
- `messages`, `text_chars` : blocs de texte entre les appels et dans la réponse finale, et leur longueur totale.
- `emojis` : nombre d'emojis.
- `openers` : blocs qui s'ouvrent par une formule de politesse (« Sure », « Great », « Bien sûr »…).
- `recap` : la réponse finale a une section de récapitulatif (« Summary », « En résumé »…).

Le rapport ajoute un tableau « Tone per run » (moyennes par harnais) dès qu'il y a plusieurs harnais.

## Levier

`DEFAULT_SYSTEM` (`crates/tmrw/src/session/mod.rs`) : réponses courtes et directes, pas de préambule ni de formule
d'ouverture, pas d'emojis sauf demande, dire ce qui a changé plutôt que ce qu'on va faire, pas de récapitulatif inutile.
Le noyau est identique d'un tour à l'autre : le préfixe de cache ne bouge pas ; la version du prompt (`core-<empreinte>`)
change une fois, avec ce texte.

## État

Métriques et consignes livrées. La mesure chiffrée contre `claude -p` reste à faire sur le VPS 100.124.123.77, qui a un
login Claude :

```sh
flock /tmp/tmrw-bench.lock tmrw bench --tasks <6 à 10 ids> --harness tmrw,claude --json out.json
```

Plafond de dépense : 3 $. Cible : `final_chars`, `openers`, `emojis` et `recap` de tmrw au niveau de ceux de Claude Code
(écart à fixer après la première mesure). Si l'écart reste, ajuster le texte du noyau, pas copier celui de Claude Code.
