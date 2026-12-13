---
id: m6ky
title: "Relecture à froid 2 · capture d'artefact hors bac à sable et sans CSP"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
step_outputs.rs ~92-115 capture_page en file:// + capture/cdp.rs ~40-54 --no-sandbox : page d'agent rendue sans la CSP de /a/<id> (tmrw-web/src/server.rs ~563). Capturer l'URL servie http://127.0.0.1:<port>/a/<id>, ou injecter la CSP et bloquer réseau et file:. Bloquant.