---
id: tocu
title: "Bac à sable allégé par défaut, sans juge en Autopilot"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
priority: urgent
---
ADR 0023 § sécurité sans friction : pas de juge LLM des commandes en Autopilot ; bac à sable ouvert au projet/worktree, caches d'outils (pnpm, npm, cargo, mise) et registres de paquets, sans quarantaine bloquante pour les paquets validés au cadrage ; fermé au reste du home (clés, tokens, autres projets) et au réseau hors registres ; réglage « bac à sable off » par projet, jamais par défaut.