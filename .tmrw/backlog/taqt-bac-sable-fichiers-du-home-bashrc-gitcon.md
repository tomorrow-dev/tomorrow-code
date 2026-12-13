---
id: taqt
title: "Bac à sable · fichiers du home (.bashrc, .gitconfig, .claude, .agents) créés dans le projet"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
VPS 2026-12-13 : notes-cli a en non suivi .agents .bash_profile .bashrc .claude .gitconfig à la racine. Le HOME du bac à sable pointe sur le projet ou un montage les y crée. Ne jamais écrire hors du projet voulu ; nettoyer.

Vu de nouveau 19:50 dans notes-cli : .agents .bash_profile .bashrc .claude .gitconfig .idea .mcp.json .profile .vscode .zprofile .zshrc non suivis. Ce sont les fichiers que le bac à sable masque par un fichier vide pendant une commande (doctor : « a missing .claude is held by an empty file ») : ils restent après. Ne jamais créer de fichier de masquage dans le dossier du projet, ou le retirer toujours (même si l'étape meurt). Lié au blocage des fusions automatiques.
