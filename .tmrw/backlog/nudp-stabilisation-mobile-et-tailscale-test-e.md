---
id: nudp
title: "Stabilisation : Mobile et Tailscale — test e2e + correction des défauts"
status: todo
rank: zzzpp
criteria:
  - {"text": "Appairage réel d'un client par `tmrw web pair` (adresse Tailscale simulée), parcours des pages en 390 px sans débordement.", "proof": "pnpm -C web/app e2e:real"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "pnpm -C web/app e2e:real"}
---
Objectif : Appairage réel d'un client par `tmrw web pair` (adresse Tailscale simulée), parcours des pages en 390 px sans débordement.

Défaut : jqe3. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
