---
id: 4s35
title: "Intégrations 5/7 : livraison surveillée après fusion"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjl
criteria:
  - {"text": "Un déploiement en échec est signalé avec ses logs et propose le rollback", "proof": "cargo test -p tmrw-work deploy_watch"}
  - {"text": "Livraison montre statut, logs et rollback", "proof": "pnpm -C web/app e2e"}
---
Objectif : Après fusion, le déploiement de prod est suivi (statut, logs) sur la page Livraison, avec « Revenir en arrière » quand le service le permet.

ADR 0028, spec web § 5.10. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : 1hw1.

Gelé jusqu'à la 0.2.0 (stabilisation).
