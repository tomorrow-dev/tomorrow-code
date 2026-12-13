---
id: f2f5
title: "Stabilisation : Captures de preuve — test e2e + correction des défauts"
status: todo
rank: zzzpm
criteria:
  - {"text": "Une étape d'interface joint sa capture ; sans navigateur, la capture est marquée indisponible et l'étape ne tombe pas.", "proof": "cargo test -p tmrw --test proof_capture"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test proof_capture"}
---
Objectif : Une étape d'interface joint sa capture ; sans navigateur, la capture est marquée indisponible et l'étape ne tombe pas.

Défaut : dbf3d894d. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
