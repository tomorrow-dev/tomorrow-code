---
id: 7oug
title: "Bac à sable : les points de montage vides des chemins protégés restent visibles du git de l'hôte tant qu'une commande tourne"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
crates/tmrw-sandbox/src/mounts.rs (Stubs) : bwrap crée sur l'hôte un fichier vide (.bashrc, .mcp.json, .idea…) pour chaque chemin protégé absent, retiré à la fin de la commande. Dans la sandbox, git les exclut (info/exclude remplacé, 1db4f5569) ; sur l'hôte, un git add -A du daemon (crates/tmrw/src/daemon/worktree.rs) pendant qu'une commande de fond tourne encore dans le worktree les commiterait vides. À vérifier : tâches de fond tuées avant le commit de l'étape, ou exclusion côté hôte.