---
id: ksst
title: "Boucle démo brained, itération 3 : défauts vus sur 0.1.16-dev (0367b001)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
priority: urgent
---
Vus en direct le 2026-12-12 vers 20 h 30 :
1. Bloc de fusion sur la carte : « My suggestion merge » (valeur brute), un seul bouton OK, la dépendance ajoutée n'est pas nommée, « Everything is green » face à « Criteria 0 of 2 proved », l'étape concernée n'est pas dite. Attendu : « Fusionner « tests de composants » ? Ajoute @testing-library/dom, user-event », boutons Fusionner / Ne pas fusionner / Voir le diff.
2. Fusion qui ajoute une dépendance validée au cadrage : ne doit plus demander (blv6, pas encore codé).
3. Plusieurs agents sur un ticket : deux lignes identiques « Agent working… thinking it over » ; attendu une ligne par agent avec le titre de son étape (n/N) et sa branche ; une seule branche affichée.
4. 46 décisions pending au journal qui n'ont plus d'objet (39 framing, 3 merge, 4 notices dont « daemon.task_failed… » non traduit) : clore toute décision dont le ticket est livré ou que remplace une nouvelle tentative, nettoyer l'existant.
5. Session de « Ajouter les tests » morte au démarrage (crash loop à 19:20 UTC, aucun message) juste après relance.
6. pilot of /home/sycatle/Workspace/tomorrow-dev/tomorrow-code: on, day and night (stopped: pilot stopped: "#182 (worktrees) : tenu par une autre session." failed twice in a row) affiche encore l'ancien motif d'arrêt (« …keeps failing ») alors que l'Autopilot tourne.
7. Commits « chore(backlog): update » toujours sur main (A6).
8. Redémarrage compté comme plantage, y compris pour les autres projets (E1).
9. Point 1 cadré : spec 5 § 5 bis (contenu, boutons Fusionner / Ne pas fusionner / Voir le diff, seulement pour une dépendance non annoncée, rattaché à l'étape).
10. Accueil, sessions récentes : titres identiques répétés (« Ajouter les tests » ×2…), simple coche ; afficher l'étape (cadrage, étape n/N, relecture) et le résultat.
11. « This week : 2 shipped » alors que 3 tickets sont « Fini ».
12. Activité vague (« thinking it over », « starting up ») : étape n/N et action courante.
13. Cloche avec badge 10 alimenté par des décisions/notices sans objet.
14. Un clic ouvre l'aide des raccourcis en plein écran (texte compact illisible) ; une requête 422 en console au même moment.
15. Interface en anglais alors que les tickets sont en français (vérifier la langue choisie et l'appliquer partout).
16. Bandeau d'astuce persistant en tête de l'Accueil.
17. Onglet Notifications (spec 5 § 5 ter) : « Decided for you » sans le ticket et avec « Ask again » ; « Updates » avec des échecs périmés de 3 h et une erreur CLI brute (« Input must be provided … --print ») en double ; « My actions » plein de « Decision taken back … · Saved » trompeurs. À refaire selon § 5 ter.
18. URGENT : les worktrees des agents vivent sous le projet (`.tmrw/worktrees/`, plus `.tmrw/tmp/main` dans un worktree) ; vitest lance les tests de toutes les copies, la preuve de « Ajouter les tests » (« le rapport ne mentionne aucun fichier de .tmrw/ ») ne peut pas passer, et chaque test/typecheck tourne N fois (sessions très longues). Décision : worktrees hors du projet, dans les données de tmrw, migration des existants.
19. Sessions de workflow (builtin:item) qui meurent au démarrage sans écrire un message (19:52 UTC, « Filtrer les tâches » et « Créer l'API des tâches » ; déjà vu à 19:20 sur « Ajouter les tests ») : reprises automatiquement (attempt 2 of 3, ok), mais cause inconnue et `tmrw logs <id>` vide. Garder stderr et la raison de sortie d'une session morte, l'afficher sur la carte et dans Sessions ; trouver la cause.
20. Liste Sessions : les sessions mortes apparaissent en ✗ sans raison, à côté de leur reprise en ✓ sous le même titre ; regrouper une étape et ses reprises sur une ligne (« repris 1 fois »).
