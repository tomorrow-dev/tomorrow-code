---
id: 5pwl
title: "Skills : routeur local par tour, score lexical BM25 (ADR 0025)"
status: todo
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
priority: high
---
Avant chaque tour : BM25 entre le message et les descriptions, correspondances paths sur les fichiers touchés, phase du pilote, projet, usage passé (skill_invocations). 0 à 3 skills au-dessus du seuil proposés dans un rappel unique, non répété s'ils sont chargés. Pas d'embeddings tant que d32f ne montre pas une précision insuffisante.

Ordre décidé le 2026-12-14 : 1) ADR 0025 (skills), 2) pilote testé et itéré en local, 3) lot tsrc du pilote. Attention forte aux tokens.
