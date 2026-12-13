---
id: 5xmo
title: "Stabilisation : Pilote et autopilote de bout en bout — test e2e + correction des défauts"
status: todo
rank: zzzpj
criteria:
  - {"text": "Autopilote sur un dépôt de test avec trois tickets dépendants (faux provider) : pris, joués, livrés et done sans intervention ; redémarrage du daemon au milieu sans rejeu ni pause.", "proof": "cargo test -p tmrw --test autopilot"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test autopilot"}
---
Objectif : Autopilote sur un dépôt de test avec trois tickets dépendants (faux provider) : pris, joués, livrés et done sans intervention ; redémarrage du daemon au milieu sans rejeu ni pause.

Défauts : ksst, 3buz, hfpp, v4ed, 3fb6ff1e3, d6eff05e1, 906d44675, f8b2b05f8, 2e9a89cbc, b9be9f60f, 3cf47b4b4. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).
