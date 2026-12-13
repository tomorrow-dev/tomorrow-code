---
id: 6j5g
title: "Bac à sable · dossiers tmrw-sandbox-* des sessions mortes jamais balayés dans /tmp"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
VPS 2026-12-13 : des dizaines de /tmp/tmrw-sandbox-* datés du 12/12 restent. sweep_dead ne tourne qu'au démarrage du daemon, et un dossier sans pid (ancien tmrw) n'est retiré qu'après 24 h sans socket ; ceux avec pid d'un processus mort restent si aucun démarrage du daemon ne suit. Balayer périodiquement.