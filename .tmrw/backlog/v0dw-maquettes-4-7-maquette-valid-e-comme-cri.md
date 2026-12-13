---
id: v0dw
title: "Maquettes 4/7 : maquette validée comme critère de preuve"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjd
criteria:
  - {"text": "Un ticket avec référence produit à la livraison une comparaison capture / maquette", "proof": "cargo test -p tmrw pilot::visual"}
  - {"text": "La revue montre la comparaison côte à côte et le rapport visuel", "proof": "pnpm -C web/app e2e"}
---
Objectif : La maquette de référence est jointe au ticket ; à la livraison, capture de l'app et maquette côte à côte, jugées par la relecture visuelle de qgnx ; le pilote publie un rapport visuel de livraison (captures, preuves, avant/après) en artefact lié au ticket.

ADR 0027, spec web § 6.6, item qgnx. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : mmwj.

Gelé jusqu'à la 0.2.0 (stabilisation).
