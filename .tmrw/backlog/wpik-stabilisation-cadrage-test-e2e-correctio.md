---
id: wpik
title: "Stabilisation : Cadrage — test e2e + correction des défauts"
status: todo
rank: zzzpi
criteria:
  - {"text": "Cadrer un ticket de bout en bout (faux provider) : questions posées une fois, recommandation prise en autopilote, dépendance seulement sur besoin de code, fiche prête.", "proof": "cargo test -p tmrw --test framing"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test framing"}
---
Objectif : Cadrer un ticket de bout en bout (faux provider) : questions posées une fois, recommandation prise en autopilote, dépendance seulement sur besoin de code, fiche prête.

Défauts : 5oun, quca, 2f59392b8, e28c455a9, e58811eeb, 69f3c476f. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
