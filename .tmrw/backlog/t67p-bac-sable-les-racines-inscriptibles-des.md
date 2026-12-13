---
id: t67p
title: "Bac à sable : les racines inscriptibles des répertoires de travail survivent à sandbox_workspace_write"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Cause des 52 worktrees sales de brained : Config::write_roots remplaçait au lieu d'ajouter ; le second appel (racines codex) effaçait les répertoires de travail, dont le gitdir commun du worktree (035a27421). git commit des exécuteurs : index.lock Read-only file system.