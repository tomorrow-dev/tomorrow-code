---
id: 5dp4
title: "tsrc : outils du sous-agent exécutés dans l'espace"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
milestone: "0.2.0"
priority: normal
---
ADR 0021, amendement du 2026-12-12. Helper tenu dans l'espace (hold + exec), proxy des outils Bash/Read/Edit/Write/Glob/Grep, politique et sandbox inchangées. Masquer la ligne de repli quand la machine supporte tsrc (déjà le cas en attendant). Vérifier les tâches parallèles des workflows. Cgroups à demander à tsrc.

Décision du 2026-12-14 : après l'ADR 0025, tester et itérer le pilote en local sur la machine de l'utilisateur, puis faire tourner les étapes du pilote dans des espaces tsrc. Référence d'outillage qui marche : ~/.cache/tmrw-work/ts.sh (tsrc ws run, jamais ws hold + wait) et tsrc.toml à la racine (7e0f1aa39). Gain observé sur nos agents : lots 80-130 min -> 12-29 min, ~110 Go de cibles par slot évités.
