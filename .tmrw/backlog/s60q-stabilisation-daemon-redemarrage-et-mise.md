---
id: s60q
title: "Stabilisation : Daemon : redémarrage et mise à jour — test e2e + correction des défauts"
status: done
rank: zzzpq
criteria:
  - {"text": "Redémarrage du service et remplacement du binaire pendant des sessions : sessions gardées, aucun faux plantage, aucun échec rejoué.", "proof": "cargo test -p tmrw --test restart"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test restart"}
---
Objectif : Redémarrage du service et remplacement du binaire pendant des sessions : sessions gardées, aucun faux plantage, aucun échec rejoué.

Défauts : ecfe, 6muh, 3b382cab4, 5d64f680e, 7ee6d1ace. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
