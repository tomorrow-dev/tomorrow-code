---
id: dayf
title: "Dossier modifié : « Mettre de côté » ou « Commiter » emporte aussi les fichiers .tmrw/ non commités"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
settle_dirty_base (review.rs ~382) fait stash push / commit -a sur tout le dossier alors que dirty_base ignore .tmrw/ : le backlog revient en arrière. Passer la liste exacte des fichiers en pathspec. Relecture à froid du 2026-12-13 sur 8f1141eea.