---
id: nxre
title: "Maquettes 6/7 : design system vivant par projet"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjf
criteria:
  - {"text": "Un ticket d'interface reçoit le design system du projet en référence", "proof": "cargo test -p tmrw pilot::design_system"}
  - {"text": "Le design system s'ouvre depuis le projet et depuis la fiche", "proof": "pnpm -C web/app e2e"}
---
Objectif : Un artefact design system par projet (jetons, typo, composants), mis à jour par les tickets de direction artistique et joint en référence aux tickets d'interface suivants.

ADR 0027, spec web § 6.6, item qgnx. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : v0dw.

Gelé jusqu'à la 0.2.0 (stabilisation).
