---
id: rp26
title: "Stabilisation : Requêtes aux fournisseurs — test e2e + correction des défauts"
status: todo
rank: zzzpg
criteria:
  - {"text": "Rejeu des historiques réels du journal (thread continue, beta refusée, réponse en pause) : aucune 400 évitable, chaque 400 classée et renvoyée une fois.", "proof": "cargo test -p tmrw-provider --test replay"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw-provider --test replay"}
---
Objectif : Rejeu des historiques réels du journal (thread continue, beta refusée, réponse en pause) : aucune 400 évitable, chaque 400 classée et renvoyée une fois.

Défauts : 76uj, hpoi, qgmx, a2fc9d28b, 35ee0105b, ca1dba245. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
