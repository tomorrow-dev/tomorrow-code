---
id: 23aa
title: "Points de reprise : sauvegarder seulement ce que l'agent touche"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Constat VPS 2026-12-12 : tmrw lancé depuis /home/sam (≈50 Go) fait un git add --all du dossier entier dans le dépôt fantôme (913 Mo après 2 min, 77 % CPU) avant de laisser travailler l'agent ; la même demande depuis ~/work/brained répond en 13 s. À faire : (1) image avant de chaque fichier modifié par Edit/Write, /rewind les restaure ; (2) Bash : instantané git léger en arrière-plan seulement dans un dépôt de taille raisonnable, sinon /rewind le dit ; (3) aucune sauvegarde ne bloque la conversation ; (4) racine = projet (git ou .tmrw), jamais ~, exclure .cache/node_modules/target/dist, plafond par session ; (5) test : faux home de plusieurs Go, premier token < 5 s. Changement de conception : ADR à écrire.