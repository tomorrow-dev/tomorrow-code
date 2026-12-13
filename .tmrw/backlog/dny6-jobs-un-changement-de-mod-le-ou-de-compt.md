---
id: dny6
title: "Jobs : un changement de modèle ou de compte casse la relance d'une session workflow"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
relaunch_with / set_flag (crates/tmrw/src/daemon/jobs.rs) ajoute --model=… après les arguments de la sous-commande workflow, qui ne l'accepte pas ; non vérifié en réel. Rapport de 5xmo, 2026-12-13.