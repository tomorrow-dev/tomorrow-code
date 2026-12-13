---
id: ox5n
title: "Pilote · boucle chaude : « 47hw was to review with no decision waiting for the person, taken back » toutes les 5,5 s"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
VPS 2026-12-13 : 417 lignes depuis ~17:20 UTC, une toutes les 5,5 s, en continu. La reprise de l'audit ne change pas l'état de l'élément (test, attempts exhausted : voir z4dh), donc l'audit suivant le retrouve identique. Une reprise doit faire avancer l'état ou s'arrêter avec la cause (« À toi ») ; deux reprises identiques de suite = incident loop. Ajouter un garde-fou générique : une même action d'audit sur un même élément plus de 3 fois en 1 min est arrêtée et signalée. Urgent.