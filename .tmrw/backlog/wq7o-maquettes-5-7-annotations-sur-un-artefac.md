---
id: wq7o
title: "Maquettes 5/7 : annotations sur un artefact ou un aperçu"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzje
criteria:
  - {"text": "Une annotation arrive à l'agent avec position, sélecteur et capture", "proof": "cargo test -p tmrw-core annotation"}
  - {"text": "Cliquer une zone et envoyer une remarque l'ajoute à la conversation", "proof": "pnpm -C web/app e2e"}
---
Objectif : Mode Annoter : la personne clique une zone d'un artefact ou d'un aperçu et écrit une remarque ; l'agent reçoit position, sélecteur et capture de la zone.

ADR 0027, spec web § 6.6. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : jeuq.

Gelé jusqu'à la 0.2.0 (stabilisation).
