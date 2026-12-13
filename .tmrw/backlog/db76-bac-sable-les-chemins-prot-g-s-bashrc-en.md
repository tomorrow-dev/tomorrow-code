---
id: db76
title: "Bac à sable : les chemins protégés (.bashrc, .env, .mcp.json, .idea…) apparaissent comme fichiers non suivis dans le worktree vu de la sandbox"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
crates/tmrw-sandbox/src/protected.rs:29-38 : vus seulement depuis la sandbox (git status du e2e), absents du disque ; un agent qui fait git add -A pourrait les commiter. À vérifier et empêcher. Rapport de 5xmo, 2026-12-13.