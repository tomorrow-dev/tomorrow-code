---
id: 1hw1
title: "Intégrations 4/7 : preview déployée par ticket"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjk
criteria:
  - {"text": "Un ticket en Test reçoit un lien de preview et le perd à sa clôture", "proof": "cargo test -p tmrw-work ticket_preview"}
  - {"text": "La fiche montre le lien de preview", "proof": "pnpm -C web/app e2e"}
---
Objectif : La branche d'un ticket se déploie chez le service détecté ; le lien de preview s'affiche sur la fiche et se supprime à la clôture du ticket.

ADR 0028, spec web § 6.7. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : 97y6.

Gelé jusqu'à la 0.2.0 (stabilisation).
