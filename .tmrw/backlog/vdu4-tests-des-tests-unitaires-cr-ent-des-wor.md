---
id: vdu4
title: "Tests : des tests unitaires créent des worktrees dans les vraies données de tmrw"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
tmrw_worktree::home() lit Dirs::from_env : les tests qui créent un worktree par le service (crates/tmrw/src/daemon/pr_set.rs the_branches_open_in_session_worktrees..., daemon/places.rs a_place_made_ahead..., session/agent_worktree.rs, session/worktree/mod.rs) écrivent dans ~/.local/share/tmrw/worktrees de la machine. Sur le VPS de Sam le 2026-12-13 : 8 dossiers api-*/web-* (worktree tmrw-42 vers /tmp/.tmpXXX disparu) et 8 dossiers repo-* vides. prune_orphans les retire désormais côté daemon, mais les tests ne devraient pas y écrire : injecter le dossier de données dans Worktrees (home_in) ou un dossier de test.