---
id: ushi
title: "Aperçus 6/9 : aperçu sur la fiche ticket"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzg
criteria:
  - {"text": "Un ticket en Test montre Aperçu à côté de Valider et lance son worktree", "proof": "pnpm -C web/app e2e"}
  - {"text": "La capture apparaît dans les preuves du ticket", "proof": "pnpm -C web/app e2e"}
---
Objectif : Fiche ticket : bouton Aperçu sur le worktree du ticket ; en Test, action principale à côté de Valider ; Capture jointe au ticket.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : 5epg.

Gelé jusqu'à la 0.2.0 (stabilisation).
