---
id: vpqs
title: "Stabilisation : Fusion et livraison — test e2e + correction des défauts"
status: todo
rank: zzzpk
criteria:
  - {"text": "Revue, fusion locale et conflit mécanique (lockfile) : travail fusionné, branches et worktrees nettoyés, fusion vide refusée, décision de la personne appliquée.", "proof": "cargo test -p tmrw --test delivery"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test delivery"}
---
Objectif : Revue, fusion locale et conflit mécanique (lockfile) : travail fusionné, branches et worktrees nettoyés, fusion vide refusée, décision de la personne appliquée.

Défauts : ihg4, z3bv, 365991e03, c5c6d75e4, 91882ca84, 7b6401ac9, 1118c6ef7. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
