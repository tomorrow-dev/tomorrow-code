---
id: gcnv
title: "Stabilisation : Sous-agents et workflows — test e2e + correction des défauts"
status: todo
rank: zzzpe
criteria:
  - {"text": "Un workflow de trois agents réels (faux provider) : chacun démarre, rend son résultat, le coût est compté au ticket ; une session qui meurt au démarrage repart une fois et laisse une trace.", "proof": "cargo test -p tmrw --test workflows"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test workflows"}
---
Objectif : Un workflow de trois agents réels (faux provider) : chacun démarre, rend son résultat, le coût est compté au ticket ; une session qui meurt au démarrage repart une fois et laisse une trace.

Défauts : psl4, 05b1fe868, 7cfb02f84, 40704306c. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
