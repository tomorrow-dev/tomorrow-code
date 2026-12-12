---
id: hfpp
title: "Freins des agents autonomes mesurés sur brained (2 h : 85 sessions, 691 appels, 14,50 $)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
priority: urgent
---
Décisions du 2026-12-12 :
1. Juge des commandes : règles d'abord (lecture, git, tests, build, outils du projet dans le worktree passent sans appel au modèle), juge seulement pour le doute ; le bac à sable reste la barrière. Constat : 509 Bash, ≥123 appels au juge (~3 s chacun).
2. Étapes annexes (capture, skills, supervision) dans la session de l'étape et seulement si utiles : capture seulement si l'outil existe et que c'est visuel ; supervision seulement sur vrai échec. Constat : 85 sessions pour ~3 tickets, 16,5 M tokens de cache relus.
3. Alerte « You appear to be stuck » seulement sur une vraie répétition (même action ou même erreur), pas après 8 étapes de lecture ; propose de replanifier. Constat : 28 alertes.
4. Erreurs répétées, toutes corrigées : dossier de travail = le worktree dès le départ (presque chaque Bash commence par cd <worktree>) ; Verify déduit la commande (pnpm test, cargo check…) si rien n'est déclaré (20 « The project declares no verification ») ; fichiers propres à tmrw (skills intégrés, rapport de mission) lisibles et écrivables (13 refus de lecture, rapport refusé « has not been read ») ; TMRW_TICKET passé aux sous-sessions du workflow (« This session serves no ticket ») ; outils du projet dans le PATH (mise, pnpm).