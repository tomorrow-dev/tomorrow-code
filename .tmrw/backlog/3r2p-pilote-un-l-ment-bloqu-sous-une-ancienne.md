---
id: 3r2p
title: "Pilote · un élément bloqué sous une ancienne règle n'est jamais réexaminé"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
notes-cli zbps bloqué à 14:15 « main broke after the merge (tomorrow-skills check) », avant le déploiement de 37cb50215 (fusion annulée renvoyée au travail) : il reste bloqué. Au démarrage du daemon, réexaminer les blocages selon les règles courantes. Chercher aussi pourquoi tomorrow-skills check passe dans le worktree et casse sur main (fichiers non suivis du dossier ?).