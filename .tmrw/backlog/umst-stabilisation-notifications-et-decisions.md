---
id: umst
title: "Stabilisation : Notifications et décisions — test e2e + correction des défauts"
status: todo
rank: zzzpo
criteria:
  - {"text": "Une notification par fait, retirée quand une tentative suivante réussit ; aucune décision sans objet dans « À toi » (vrai daemon).", "proof": "pnpm -C web/app e2e:real"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "pnpm -C web/app e2e:real"}
---
Objectif : Une notification par fait, retirée quand une tentative suivante réussit ; aucune décision sans objet dans « À toi » (vrai daemon).

Défauts : a98839e99, 72c40fb13, 6e7617e4d, 93bc3799e. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
