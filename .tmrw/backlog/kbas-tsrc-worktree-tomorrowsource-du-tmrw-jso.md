---
id: kbas
title: "tsrc : worktree.tomorrowSource du tmrw.jsonc de l'utilisateur ignoré"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
WorktreeSettings::load (crates/tmrw-worktree/src/settings.rs) ne lit que .tmrw/tmrw.local.jsonc, .tmrw/tmrw.jsonc du projet et les fichiers de Claude Code ; ~/.config/tmrw/tmrw.jsonc n'est jamais lu. Sur le VPS, "worktree": {"tomorrowSource": true} y était posé sans aucun effet ; il a fallu l'écrire dans le .tmrw/tmrw.local.jsonc de chaque projet. Le réglage utilisateur de tmrw devrait compter (après les fichiers du projet, avant ceux de Claude Code).