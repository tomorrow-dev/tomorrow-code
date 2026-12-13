---
id: pim7
title: "Daemon : les commandes des sessions (pnpm, vite) restent orphelines après l'arrêt du service"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Les commandes des sessions (pnpm, sh, node) survivent à l'arrêt (KillMode=process, voulu) mais personne ne les reprend ni ne les arrête ensuite : serveurs de dev orphelins qui gardent des ports et de la mémoire. Vu sur le VPS de Sam le 2026-12-13, phase de stabilisation 0.2.0.