---
id: zz63
title: "Le daemon supprime seul les worktrees d'agents fusionnés et propres"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzs
---
Une passe par heure, hors de la boucle : worktree d'agent sans modif ni fichier non suivi, branche deja sur main (ancetre, git cherry sans +, memes blobs), aucune session ni process dedans. Jamais un worktree sale.