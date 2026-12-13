---
id: lvqw
title: "Workflow : une étape meurt quand un agent() ne rend rien (« the agent gave no result: EOF while parsing »)"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
Journal d'incidents du VPS, 2026-12-13 ~14:15-14:25 UTC : 3 sessions d'étape d'ol55 (nœuds 2239, 2243, 2247) mortes en erreur « Error: Error: the agent gave no result: EOF while parsing… ». Un agent qui ne rend rien (sortie vide, coupure) doit être relancé une fois puis remonter une cause lisible, jamais tuer la session de l'étape.