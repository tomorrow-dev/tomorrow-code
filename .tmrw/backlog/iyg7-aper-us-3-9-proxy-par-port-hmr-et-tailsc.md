---
id: iyg7
title: "Aperçus 3/9 : proxy par port, HMR et Tailscale Serve"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzd
criteria:
  - {"text": "Requête sans jeton refusée, avec jeton relayée ; un upgrade websocket passe", "proof": "cargo test -p tmrw-web preview_proxy"}
  - {"text": "Avec Tailscale, l'URL rendue est celle de Serve sur le port de l'aperçu", "proof": "cargo test -p tmrw-web access::"}
---
Objectif : Un port proxy par aperçu (app à la racine, websocket HMR relayé), authentification du daemon devant ; publication Tailscale Serve sur le nom de la machine (réutilise `crates/tmrw-web/src/access.rs`), sinon URL de tunnel SSH. Jamais Funnel.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : kjcq.

Gelé jusqu'à la 0.2.0 (stabilisation).
