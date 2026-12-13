---
id: ntmk
title: "Livraison : sans projet (batch, projet retiré), la fusion locale vise le dossier courant du daemon"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Régression de de8e14b4a : merge_locally/discard utilisent root_of(pr), qui retombe sur current_dir ; quand le worktree existe, déduire le dépôt du worktree. Relecture à froid du 2026-12-13 sur 8f1141eea.