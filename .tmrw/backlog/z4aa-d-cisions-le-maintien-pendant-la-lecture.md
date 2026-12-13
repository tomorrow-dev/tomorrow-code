---
id: z4aa
title: "Décisions : le maintien pendant la lecture peut repousser une échéance sans fin et ressusciter une décision tranchée"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
holdWhileRead (web) maintient toutes les décisions toutes les 2 min sans test de visibilité ni plafond ; hold_decision (web.rs) réécrit Pending sans vérifier que l'état lu est le dernier (658dae404). Relecture à froid du 2026-12-13 sur 8f1141eea.