---
id: faee
title: "release.sh : rapide et relançable"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Compile avec -j 6 et nice -n 19 (lent sur machine libre) ; cibles en série ; une relance après interruption échoue car le commit de version est déjà sur main ; build distant en échec (404 sur la dépendance git tomorrow-source sans accès). 0.1.15 publiée à la main, aarch64 à ajouter.