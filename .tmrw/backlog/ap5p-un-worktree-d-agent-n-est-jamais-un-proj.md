---
id: ap5p
title: "Un worktree d'agent n'est jamais un projet de la barre latérale"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzw
---
Sur le VPS de Sam, deux entrées khto-… sont apparues dans « Projets » : sessions du pilote dont le worktree (sous les données de tmrw, depuis d97fb76b1) avait été retiré, donc sans .git pour remonter au dépôt principal. Le cwd sous tmrw_worktree::home d'un projet du registre rattache désormais la session à ce projet.