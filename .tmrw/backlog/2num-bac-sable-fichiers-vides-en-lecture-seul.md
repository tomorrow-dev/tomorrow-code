---
id: 2num
title: "Bac à sable · fichiers vides en lecture seule laissés dans le dossier du projet (.claude, .bashrc, .env…)"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
notes-cli sur le VPS : .agents, .bash_profile, .bashrc, .claude, .env, .gitconfig, .idea, .mcp.json, .profile, .vscode, .zprofile, .zshrc sont des fichiers vides r--r--r-- créés le 13/12 14:02 à la racine du projet, non suivis (git status les montre). Ce sont les points de montage des masques du bac à sable restés sur disque. Effets : l'agent de zbps n'a pu lire aucun fichier (« .claude/settings.local.json: Not a directory »), le dossier du projet est sale, et un git add -A les committerait. Le bac à sable doit masquer sans créer de fichier dans le projet, ou les retirer à la sortie.