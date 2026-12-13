---
id: 7ast
title: "Stabilisation : Installation et premier lancement — test e2e + correction des défauts"
status: todo
rank: zzzpa
criteria:
  - {"text": "install.sh sur une machine vierge, premier `tmrw` dans un projet et dans `~` : projet proposé, aucun instantané de `~`, premier token < 5 s.", "proof": "cargo test -p tmrw --test first_run"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test first_run"}
---
Objectif : install.sh sur une machine vierge, premier `tmrw` dans un projet et dans `~` : projet proposé, aucun instantané de `~`, premier token < 5 s.

Défauts : bubg, 23aa, 98fca11c6, zwc2. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
