---
id: 0025
title: "Points de reprise : ne sauvegarder que le projet, sans jamais bloquer la conversation"
status: accepted
spec: 1
paths: ["crates/tmrw-tools/src/checkpoints.rs", "crates/tmrw-core/src/snapshots.rs"]
---

## Context

Lancé depuis un dossier personnel de 50 Go (VPS, 2026-12-12), tmrw faisait un `git add --all` du dossier
entier dans le dépôt fantôme avant le premier outil : 913 Mo en 2 min, la conversation à l'arrêt. Depuis le
projet, la même demande répondait en 13 s. Le point de reprise passait avant le travail de l'agent.

## Decision

- **Racine bornée** : jamais de point de reprise quand la racine est le dossier personnel, l'un de ses
  parents ou `/` ; pas d'exigence de `.git` ou `.tmrw`. `.cache`, `node_modules`, `target`, `dist` et les
  fichiers au-delà de la taille limite restent hors du dépôt fantôme, avec le `.gitignore` de la personne.
- **Jamais bloquant** : l'instantané d'un tour tourne sur un fil à part ; un outil l'attend au plus
  `SNAPSHOT_WAIT` (3 s), puis s'exécute pendant que l'instantané finit en arrière-plan.
- **Image avant** : tant que l'instantané n'a pas fini, Edit et Write gardent l'état d'avant du fichier
  qu'ils touchent ; l'undo et `/rewind` le remettent. Ce que Bash change pendant ces secondes peut rester :
  c'est le prix accepté pour ne jamais faire attendre.

## Consequences

- Un gros projet ne ralentit plus le premier tour ; la garantie de reprise y devient partielle pour Bash.
- Reste à borner la taille du dépôt fantôme par session et à tenir un test « faux home de plusieurs Go,
  premier token < 5 s ».
