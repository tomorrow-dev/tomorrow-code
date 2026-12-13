---
id: u1pl
title: "Stabilisation : Backlog et tickets — test e2e + correction des défauts"
status: todo
rank: zzzph
criteria:
  - {"text": "Créer, ranger, changer de statut en CLI et depuis Travail (vrai daemon) : fichiers cohérents, aucun commit sur main, page à jour en moins d'une seconde.", "proof": "pnpm -C web/app e2e:real"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "pnpm -C web/app e2e:real"}
---
Objectif : Créer, ranger, changer de statut en CLI et depuis Travail (vrai daemon) : fichiers cohérents, aucun commit sur main, page à jour en moins d'une seconde.

Défauts : y45v, 07520d9ee, 5e25e908b, c3a177ec6, ddau. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
