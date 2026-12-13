---
id: krvj
title: "Stabilisation : Capacité, quotas et coûts — test e2e + correction des défauts"
status: todo
rank: zzzpn
criteria:
  - {"text": "Page Capacité contre le vrai daemon : quotas lus, dépense d'un ticket qui inclut ses sous-agents.", "proof": "pnpm -C web/app e2e:real"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "pnpm -C web/app e2e:real"}
---
Objectif : Page Capacité contre le vrai daemon : quotas lus, dépense d'un ticket qui inclut ses sous-agents.

Défauts : 7cfb02f84, jxjo, 8qjk. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
