---
id: 3fec
title: "tsrc : banc avant/après sur ce dépôt"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Temps, tokens, disque : 4 sous-agents en worktree vs workspace, via tmrw bench.

Mesure du 2026-12-13 (ce dépôt, commit 49f1b29e2, machine de dev, 4 places de travail au même commit) :
- 4 worktrees git : création 7,67 s, disque 279 Mo.
- 4 espaces tsrc (`tsrc ws create`, instantané partagé) : création 3,82 s, disque 70 Mo (instantané) + 4 × 376 Ko.
Reste à mesurer : tokens et temps de build de 4 vrais sous-agents par `tmrw bench` (non lancés : coût modèle).
