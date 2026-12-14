---
id: dkjb
title: "tsrc : les étapes du pilote ne tournent jamais dans un espace tsrc"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
milestone: "0.2.0"
priority: normal
---
Avec worktree.tomorrowSource, place() (crates/tmrw/src/daemon/autonomy.rs) fait toujours un git worktree et n'y copie que les couches chaudes (WarmSeed::seed, cp -a --reflink=auto : copie complète sur ext4, plusieurs Go de target par étape). Seuls les sous-agents isolation: worktree reçoivent un espace tsrc. Le gain disque et chemin partagé de tsrc (cache par chemin unique) ne profite donc pas au pilote, qui est le gros consommateur de worktrees.

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
