---
id: t6fx
title: "Aperçus 7/9 : projets non-web (API, Expo, CLI/TUI)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzh
criteria:
  - {"text": "Chaque type de projet montre la bonne action, aucun bouton sans recette", "proof": "pnpm -C web/app e2e"}
  - {"text": "Le terminal d'Essayer refuse la saisie", "proof": "cargo test -p tmrw preview::demo"}
---
Objectif : API : `/docs` ou healthcheck + requête d'exemple ; Expo : QR ; CLI/lib/TUI : « Essayer » = `run.demo` en terminal lecture seule, sinon tests ; rien à montrer : pas de bouton.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : ushi.

Gelé jusqu'à la 0.2.0 (stabilisation).
