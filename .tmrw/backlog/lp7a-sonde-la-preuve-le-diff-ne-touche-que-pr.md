---
id: lp7a
title: "Sonde · la preuve « le diff ne touche que probe.txt » échoue alors que la branche ne touche que probe.txt"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
probe 4o36 bloqué 17:28 (même échec deux fois) ; git diff main...4o36 = probe.txt seul. La commande de preuve voit l'état du dossier (.tmrw/ non suivi) ou une mauvaise base. Une preuve se juge sur le diff de la branche contre sa base, .tmrw exclu.