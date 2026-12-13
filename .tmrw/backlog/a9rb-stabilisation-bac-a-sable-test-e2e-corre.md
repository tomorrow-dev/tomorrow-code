---
id: a9rb
title: "Stabilisation : Bac à sable — test e2e + correction des défauts"
status: todo
rank: zzzpc
criteria:
  - {"text": "Une session dans un worktree d'agent écrit dans le worktree et le gitdir commun, rien d'autre ; les racines de plusieurs appels s'additionnent.", "proof": "cargo test -p tmrw --test sandbox"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test sandbox"}
---
Objectif : Une session dans un worktree d'agent écrit dans le worktree et le gitdir commun, rien d'autre ; les racines de plusieurs appels s'additionnent.

Défauts : b8f46cce3, 035a27421, tocu. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
