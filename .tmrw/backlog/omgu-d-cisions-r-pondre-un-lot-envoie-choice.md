---
id: omgu
title: "Décisions : répondre à un lot envoie choice:null pour une question déjà tranchée par le minuteur, et l'erreur 422 s'affiche"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
« Questions sur notes-cli » (2 questions, « seul dans 1 min ») : la première, tranchée par le minuteur pendant la réponse, part avec choice:null et revient en 422 « the decision was already settled ». Une question déjà tranchée doit être ignorée sans erreur. Constaté en répondant aux décisions sur le VPS de Sam, 2026-12-13 (4df086198).