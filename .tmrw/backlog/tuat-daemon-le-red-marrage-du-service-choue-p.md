---
id: tuat
title: "Daemon : le redémarrage du service échoue parfois « unavailable resources » puis repart seul"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Observé sur le VPS de Sam au déploiement (systemctl --user restart) ; suspect : processus restés (vite lancés à la main). Lié à s60q. Reste de l'audit UX (lot A2, 2026-12-13), phase de stabilisation 0.2.0. Rapport : ~/Workspace/tomorrow-dev/ux-audit/index.html.