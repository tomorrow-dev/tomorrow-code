---
id: 3buz
title: "Boucle démo brained, itération 2 : défauts vus sur 0.1.16-dev"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
priority: urgent
---
Vus en direct sur le VPS de sam le 2026-12-12 (après la vague 1). À corriger dans la prochaine itération (fix → binaire release → scp → retest sur le VPS) :
1. Le menu d'état du ticket dans le web n'enregistre pas le changement (clic sur Done sans effet côté daemon ; la CLI marche).
2. Le web ne suit pas un changement d'état fait ailleurs (CLI, pilote) : la carte reste « In progress » sans rechargement.
3. Un ticket dont toutes les étapes sont fusionnées ne passe pas seul à « Fini » ; un ticket « Fini » repassait « En cours » à cause d'étapes en attente d'une tentative abandonnée (corrigé : stranded() dans unmerged_done).
4. Le redémarrage du daemon compte encore comme un plantage (6 tickets « crash loop » à l'installation) — E1/6muh.
5. Pendant son exécution, un ticket reste « À faire » sur le Tableau (B2).
6. Mentions périmées « Blocked: … » / « Not delivered: crash loop » dans la description (B2).
7. Une décision de fusion déjà exécutée restait « pending » au journal et réapparaissait dans À toi (« Deliver " Task"? »).
8. L'utilisateur voit encore « Sonnet » quelque part dans le web alors que toutes les sessions récentes tournent en Opus : localiser (pastille, liste, valeur par défaut affichée).
9. Le test d'acceptation a créé 11 dépôts privés sur le compte GitHub de sam (corrigé : plus de distant sans compte de test) ; suppression en attente de sam (delete_repo).
10. Un projet supprimé (acceptance-*) laisse ses entrées dans tmrw.jsonc.
11. Mettre à jour le binaire coupe les sessions ; respawn manuel nécessaire.
12. Les skills proposés en fin de ticket (`.tmrw/skills-proposed/`, `tmrw skills`) s'affichent en haut de Travail, sans titre, sous leur identifiant kebab-case, avec Keep/Discard, comme s'ils étaient des tickets. Décision : ils vont dans « À toi » sous « Ce que l'agent a appris », en phrase lisible avec le ticket d'origine, Garder/Ignorer ; en Autopilot, un skill propre au projet et réversible est gardé automatiquement avec une ligne « Appris et gardé : … » et Annuler.
