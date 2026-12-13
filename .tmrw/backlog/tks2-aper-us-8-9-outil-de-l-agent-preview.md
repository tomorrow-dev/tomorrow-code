---
id: tks2
title: "Aperçus 8/9 : outil de l'agent Preview"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzi
criteria:
  - {"text": "L'outil rend URL et capture, la carte s'affiche dans le fil web", "proof": "pnpm -C web/app e2e"}
  - {"text": "La variante de Command/Event est liée côté web", "proof": "cargo test -p tmrw --test web_bindings"}
---
Objectif : Outil qui lance l'aperçu géré et rend URL + capture ; carte « Aperçu prêt ↗ » avec vignette dans la conversation (TUI : ligne avec lien) ; consigne système : jamais de serveur en `&`.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : t6fx.

Gelé jusqu'à la 0.2.0 (stabilisation).
