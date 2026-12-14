---
id: kbas
title: "tsrc : worktree.tomorrowSource du tmrw.jsonc de l'utilisateur ignoré"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
milestone: "0.2.0"
priority: normal
---
WorktreeSettings::load (crates/tmrw-worktree/src/settings.rs) ne lit que .tmrw/tmrw.local.jsonc, .tmrw/tmrw.jsonc du projet et les fichiers de Claude Code ; ~/.config/tmrw/tmrw.jsonc n'est jamais lu. Sur le VPS, "worktree": {"tomorrowSource": true} y était posé sans aucun effet ; il a fallu l'écrire dans le .tmrw/tmrw.local.jsonc de chaque projet. Le réglage utilisateur de tmrw devrait compter (après les fichiers du projet, avant ceux de Claude Code).

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
