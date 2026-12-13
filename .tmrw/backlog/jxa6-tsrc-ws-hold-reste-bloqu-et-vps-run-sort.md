---
id: jxa6
title: "tsrc · ws hold reste bloqué et vps-run sort en erreur malgré une commande verte"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
VPS 2026-12-13 ~18:10 UTC : cinq tsrc ws hold (slots 3, 4, 6, 7, 9) sur la même couche target-cc77c8810ec592b3 bloqués plus de 15 min sans rien imprimer, aucun cargo derrière. Et vps-run rend 2 (check) ou 1 (test) alors que cargo affiche Finished ou test result: ok. Les agents ne peuvent plus se fier au code de sortie ni à la garde de chemin.