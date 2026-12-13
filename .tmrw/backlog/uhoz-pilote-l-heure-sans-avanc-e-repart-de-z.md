---
id: uhoz
title: "Pilote · l'heure sans avancée repart de zéro à chaque redémarrage du daemon"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
dxdg (3a1ae75b7) garde en mémoire depuis quand chaque élément n'avance pas : un daemon redémarré plus d'une fois par heure (mises à jour, nightly) ne pose jamais la question. Persister l'horodatage (journal ou fichier à côté).