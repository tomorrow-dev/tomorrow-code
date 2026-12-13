---
id: mmwj
title: "Maquettes 3/7 : directions au choix sur la fiche ticket"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjc
criteria:
  - {"text": "Choisir une direction l'enregistre comme référence du ticket", "proof": "cargo test -p tmrw-work reference"}
  - {"text": "La fiche montre les directions et Choisir / Mélanger…", "proof": "pnpm -C web/app e2e"}
---
Objectif : Avant un ticket d'interface, l'agent ou le pilote publie 2 ou 3 maquettes en artefacts ; la fiche les montre avec Choisir et Mélanger… ; le choix devient la référence du ticket.

ADR 0027, spec web § 6.6, item qgnx. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : jeuq, qgnx.

Gelé jusqu'à la 0.2.0 (stabilisation).
