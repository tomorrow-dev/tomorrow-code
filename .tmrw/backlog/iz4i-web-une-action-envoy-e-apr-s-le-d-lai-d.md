---
id: iz4i
title: "Web : une action envoyée après le délai d'annulation se perd si la page se recharge ou se ferme"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
Sur le VPS (2026-12-13), « Fusionner » sur l'étape 8 de khto n'est jamais arrivé au daemon : la commande ne part qu'après les 6 s du délai d'annulation et rien ne la sauve si la page se cache entre-temps.