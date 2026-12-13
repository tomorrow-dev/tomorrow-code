---
id: 80wp
title: "Stabilisation : Session web — test e2e + correction des défauts"
status: done
rank: zzzpb
criteria:
  - {"text": "Le banc `e2e/real.ts` contre le vrai daemon entre dans la garde : envoi d'un message, flux suivi, coupure réseau et reprise sans rechargement, défilement stable, modèle de la session affiché.", "proof": "pnpm -C web/app e2e:real"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "pnpm -C web/app e2e:real"}
---
Objectif : Le banc `e2e/real.ts` contre le vrai daemon entre dans la garde : envoi d'un message, flux suivi, coupure réseau et reprise sans rechargement, défilement stable, modèle de la session affiché.

Défauts : aac0dbb99, b4176cade, nunh, 634f38d63, divr, om55. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
