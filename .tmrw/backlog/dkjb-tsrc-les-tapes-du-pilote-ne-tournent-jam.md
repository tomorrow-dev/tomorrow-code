---
id: dkjb
title: "tsrc : les étapes du pilote ne tournent jamais dans un espace tsrc"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Avec worktree.tomorrowSource, place() (crates/tmrw/src/daemon/autonomy.rs) fait toujours un git worktree et n'y copie que les couches chaudes (WarmSeed::seed, cp -a --reflink=auto : copie complète sur ext4, plusieurs Go de target par étape). Seuls les sous-agents isolation: worktree reçoivent un espace tsrc. Le gain disque et chemin partagé de tsrc (cache par chemin unique) ne profite donc pas au pilote, qui est le gros consommateur de worktrees.