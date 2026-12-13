---
id: k6uh
title: "Stabilisation : Projets et worktrees — test e2e + correction des défauts"
status: todo
rank: zzzpl
criteria:
  - {"text": "Ajouter, renommer, supprimer un projet ; worktrees d'agents dans les données de tmrw, supprimés une fois sur main, sessions rattachées au projet.", "proof": "cargo test -p tmrw --test projects"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test projects"}
---
Objectif : Ajouter, renommer, supprimer un projet ; worktrees d'agents dans les données de tmrw, supprimés une fois sur main, sessions rattachées au projet.

Défauts : d97fb76b1, 3fc0c692a (zz63), e6a32fea7, 81187a3b6, zwc2. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
