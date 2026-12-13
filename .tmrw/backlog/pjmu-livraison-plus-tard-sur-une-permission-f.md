---
id: pjmu
title: "Livraison : « Plus tard » sur une permission finit en « Livrer ? » puis en ticket fait sans code"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
settle_grants laisse le nœud en WaitingDecision sans fichier ask ; lost_waits retient « merge » ; la fusion vide passe par adds_nothing → satisfied_by_main (884912a6f) en contournant la règle de guard (nothing_written || proven). Relecture à froid du 2026-12-13 sur 8f1141eea.