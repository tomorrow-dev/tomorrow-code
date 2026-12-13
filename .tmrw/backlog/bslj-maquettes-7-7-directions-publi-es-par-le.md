---
id: bslj
title: "Maquettes 7/7 : directions publiées par le pilote au cadrage"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjg
criteria:
  - {"text": "Un ticket d'interface sans référence reste en cadrage jusqu'au choix d'une direction", "proof": "cargo test -p tmrw pilot::directions"}
---
Objectif : Au cadrage d'un ticket d'interface, le pilote lance la publication de 2 ou 3 directions (ou de la base jetons + composants pour un projet sans design system) et attend le choix avant le travail.

ADR 0027, item qgnx. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : mmwj, nxre.

Gelé jusqu'à la 0.2.0 (stabilisation).
