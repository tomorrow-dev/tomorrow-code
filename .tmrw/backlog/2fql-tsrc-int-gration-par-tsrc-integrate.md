---
id: 2fql
title: "tsrc : intégration par tsrc integrate"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
milestone: "0.2.0"
priority: normal
---
ADR 0021. Le sous-agent rebase, résout, vérifie (tsrc.toml) et merge sous verrou ; échec rendu au même agent.

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
