---
id: 6x6u
title: "Aperçus 4/9 : API web et CLI `tmrw preview`, `/preview`"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzze
criteria:
  - {"text": "L'API lance, liste et arrête un aperçu ; l'OpenAPI est à jour", "proof": "tmrw api openapi | diff - sdk/openapi.json"}
  - {"text": "`tmrw preview list` montre projet, branche, durée, URL", "proof": "cargo test -p tmrw cli_preview"}
---
Objectif : Routes `/api/v1/previews` (lister, lancer dev|prod sur projet ou branche, arrêter, journal) et événements temps réel ; `tmrw preview [--prod] [--branch]`, `tmrw preview stop|list`, commande `/preview` du TUI.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : iyg7.

Gelé jusqu'à la 0.2.0 (stabilisation).
