---
id: jjpv
title: "Pilote · en autopilote (merge auto), les livraisons restent en test : fichiers non suivis du projet comptés comme modifications de la personne"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
VPS 2026-12-13 19:50 : textstat (level autopilot, merge auto) a 4 éléments en test (gz7d, kanr, sjf2, thx6), branches prêtes, rien fusionné depuis 14:51 ; feux attend thx6. Hypothèse forte : review::dirty_files compte les fichiers non suivis du dossier du projet (.tmrw/backlog/, .tmrw/tmrw.local.jsonc ; notes-cli et brained idem) et autonomy.rs ~1850 demande alors à la personne. Les fichiers non suivis ne bloquent pas une fusion locale ; .tmrw/ jamais. Vérifier sur le journal, corriger, scénario. Priorité maximale : c'est ce qui arrête l'autopilote.