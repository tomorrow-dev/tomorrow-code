---
id: pfu6
title: "Stabilisation : Release et nightly — test e2e + correction des défauts"
status: todo
rank: zzzpr
criteria:
  - {"text": "`release/release.sh` relançable et la nightly publient des binaires signés ; l'installation depuis la release fonctionne.", "proof": "release/nightly.sh"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "release/nightly.sh"}
---
Objectif : `release/release.sh` relançable et la nightly publient des binaires signés ; l'installation depuis la release fonctionne.

Défauts : faee, 7db89aecf. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
