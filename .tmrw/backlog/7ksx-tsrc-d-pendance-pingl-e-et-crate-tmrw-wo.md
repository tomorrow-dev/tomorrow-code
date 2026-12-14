---
id: 7ksx
title: "tsrc : dépendance épinglée et crate tmrw-workspace"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
milestone: "0.2.0"
priority: normal
---
ADR 0021. Crates tsrc-ws/integrate/config en git rev ; une abstraction Workspace (tsrc ou worktree) avec détection des userns et repli.

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
