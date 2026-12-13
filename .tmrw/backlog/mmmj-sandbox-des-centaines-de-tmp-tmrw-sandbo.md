---
id: mmmj
title: "Sandbox : des centaines de /tmp/tmrw-sandbox-* et /tmp/tmrw-<pid> restent après les sessions"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
Sur le VPS de Sam (2026-12-13) : 367 dossiers /tmp/tmrw-sandbox-* et 877 /tmp/tmrw-<pid> de sessions finies. Ils doivent partir avec leur session (fin de session, puis au démarrage du daemon pour ceux dont le pid est mort). Vu pendant s60q.