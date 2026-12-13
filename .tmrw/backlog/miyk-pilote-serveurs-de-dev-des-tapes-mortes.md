---
id: miyk
title: "Pilote · serveurs de dev des étapes mortes laissés en vie (orphelins vite rattachés à systemd)"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
VPS 2026-12-13 ~19:30 : 4 vite de brained vivent depuis 3 h (worktrees ol55-2239, -2241, -2247 supprimé, mfbo), parent systemd --user ; celui de mfbo tient le port 5173 que Sam et les captures prennent pour l'app. Une étape qui finit ou meurt arrête tout son arbre de processus (cgroup de l'étape), 51b54e993 ne le couvre pas.