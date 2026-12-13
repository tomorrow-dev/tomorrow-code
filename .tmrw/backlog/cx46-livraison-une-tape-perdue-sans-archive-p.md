---
id: cx46
title: "Livraison : une étape perdue sans archive passe « fait » sur des preuves impossibles à lancer ou vides"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
lost_step (autonomy.rs ~1858) clôt par satisfied_by_main si run_proofs ne trouve pas d'échec ; or une preuve « outil absent » compte comme réussie et une preuve vide passe. Seule une archive qui n'apporte rien à main doit clore l'étape. Relecture à froid du 2026-12-13 sur 8f1141eea.