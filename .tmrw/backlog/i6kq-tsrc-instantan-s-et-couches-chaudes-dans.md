---
id: i6kq
title: "tsrc : instantanés et couches chaudes dans le projet, sans ménage"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
milestone: "0.2.0"
priority: normal
---
HOME = <projet>/.tmrw/tsrc (crates/tmrw-workspace/src/tsrc.rs) : snapshots/<sha> par commit de HEAD, warm/ et workspaces/ vivent dans le dépôt de l'utilisateur, non ignorés par git (cf. d97fb76b1 qui a sorti les worktrees d'agent vers les données de tmrw). Les snapshots ne sont jamais supprimés (seul warm/ a un gc LRU 4) : un instantané complet par commit de main s'accumule. Les mettre sous les données de tmrw et nettoyer les snapshots qu'aucun espace ni couche n'utilise.

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
