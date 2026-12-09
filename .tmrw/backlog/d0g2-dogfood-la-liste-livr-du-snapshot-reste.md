---
id: d0g2
title: "Dogfood : `delivered` du snapshot reste vide pour les items du backlog suivi (la liste « livré » de l'accueil web)."
status: todo
milestone: usage-quotidien-premium
rank: zzzp
criteria:
  - {"text": "Après deux livraisons du pilote sur `.tmrw/backlog`, `snapshot.delivered` les liste avec leur lien de PR"}
  - {"text": "`bench/autonomy-dogfood.sh` le vérifie"}
---
Trouvé par `bench/autonomy-dogfood.sh` (2026-12-09) : le résumé du soir et la période « aujourd'hui » comptent trois livraisons (corrigé pour la période), mais la liste `delivered` du snapshot reste vide : elle lit les transitions de tickets des sources distantes, pas le journal de livraison du pilote (`productivity.jsonl`).
