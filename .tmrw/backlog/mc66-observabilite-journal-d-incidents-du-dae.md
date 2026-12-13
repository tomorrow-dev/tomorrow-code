---
id: mc66
title: "Observabilité : journal d'incidents du daemon avec alerte"
status: todo
rank: zzzps
criteria:
  - {"text": "Le daemon tient un journal d'incidents (plantage, session morte, boucle, étape en échec répété, intervention manuelle) et envoie une alerte dès le premier ; `tmrw doctor` le lit.", "proof": "cargo test -p tmrw --test incidents"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test incidents"}
---
Objectif : Le daemon tient un journal d'incidents (plantage, session morte, boucle, étape en échec répété, intervention manuelle) et envoie une alerte dès le premier ; `tmrw doctor` le lit.

Liés : uyif, sk22, vjz2. Sert le critère des 3 jours sans incident. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
