---
id: w5wv
title: "Skills : noyau injecté et références à la demande (ADR 0025)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Au-dessus d'un seuil haut, ou pour la phase du pilot (tomorrow.method), tmrw injecte le noyau du skill (core.md ou section balisée : règles et checklist de fini), une fois par session ou par compaction, avec l'index de ses références. directive() injecte le noyau au lieu de « run the skill /Y ». Le corps complet ne vient que sur un appel explicite. Dépend du format noyau de tomorrow-skills (ADR 0038 là-bas).