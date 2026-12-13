---
id: bcga
title: "Décisions : deux étapes d'un même ticket annulent mutuellement leurs questions de permission (boucle)"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
ask_permission et ask_decision ne portent pas "node" : Moot::key les confond, revive_lost_waits relance une session à chaque tour, sans limite. Relecture à froid du 2026-12-13 sur 8f1141eea.