---
id: w5wv
title: "Skills : noyau injecté et références à la demande (ADR 0025)"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Au-dessus d'un seuil haut, ou pour la phase du pilot (tomorrow.method), tmrw injecte le noyau du skill (core.md ou section balisée : règles et checklist de fini), une fois par session ou par compaction, avec l'index de ses références. directive() injecte le noyau au lieu de « run the skill /Y ». Le corps complet ne vient que sur un appel explicite. Dépend du format noyau de tomorrow-skills (ADR 0038 là-bas).

Livré (pilote, `tomorrow.method`) : `Method::directive` injecte le noyau de la skill de la phase dans la tâche de l'étape, une fois par session, avec l'index de ses `references/` ; « run the skill /Y » ne reste qu'en repli quand le noyau est illisible.

Format de noyau attendu de tomorrow-skills, dans cet ordre : `core.md` à côté du `SKILL.md`, ou une section `<!-- core -->` … `<!-- /core -->` dans le `SKILL.md` (elle porte alors sa propre checklist). Les hubs 3.0.0 n'en déclarent aucun : repli sur l'ouverture du `SKILL.md` (loi de fer) + ses sections dont le titre contient rule, law, red flag, step, loop ou harness, puis `checklist.md`. `harness/tmrw.md` et l'index des références suivent dans tous les cas.

Reste hors de cet item : l'injection au-dessus d'un seuil haut du routeur (item du routeur) et la réinjection après compaction (item séparé).
