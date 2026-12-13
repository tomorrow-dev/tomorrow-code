---
id: jeuq
title: "Artefacts 2/7 : artefacts liés à la session et ouverts en onglet"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjb
criteria:
  - {"text": "Une version d'artefact porte l'id de session et de ticket", "proof": "cargo test -p tmrw-tools artifact"}
  - {"text": "Publier un artefact ouvre son onglet dans la session", "proof": "pnpm -C web/app e2e"}
---
Objectif : Un artefact garde sa session et son ticket ; sa publication ouvre seule un onglet Artefact dans la session, comme le lancement d'un aperçu ouvre l'onglet Aperçu ; le prompt de l'agent l'encourage à publier maquettes, rapports et schémas.

ADR 0027, spec web § 6.6. Outil `crates/tmrw-tools/src/artifact.rs`, table `artifact_versions`. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : n291.

Gelé jusqu'à la 0.2.0 (stabilisation).
