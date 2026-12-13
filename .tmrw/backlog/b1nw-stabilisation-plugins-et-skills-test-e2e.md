---
id: b1nw
title: "Stabilisation : Plugins et skills — test e2e + correction des défauts"
status: todo
rank: zzzpd
criteria:
  - {"text": "Un plugin installé en scope user, project et managed charge ses skills, `/frame` compris.", "proof": "cargo test -p tmrw --test plugins"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test plugins"}
---
Objectif : Un plugin installé en scope user, project et managed charge ses skills, `/frame` compris.

Défauts : ajwa (a6f1acfd7), ftyf. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
