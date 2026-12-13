---
id: 5pwl
title: "Skills : routeur local par tour, score lexical BM25 (ADR 0025)"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Avant chaque tour : BM25 entre le message et les descriptions, correspondances paths sur les fichiers touchés, phase du pilote, projet, usage passé (skill_invocations). 0 à 3 skills au-dessus du seuil proposés dans un rappel unique, non répété s'ils sont chargés. Pas d'embeddings tant que d32f ne montre pas une précision insuffisante.