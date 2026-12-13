---
id: zk6b
title: "Aperçus 9/9 : pastille « N aperçus » dans la barre latérale"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzj
criteria:
  - {"text": "La pastille compte les aperçus actifs et Tout arrêter les arrête", "proof": "pnpm -C web/app e2e"}
  - {"text": "Atteindre la limite ouvre la liste avec l'explication", "proof": "pnpm -C web/app e2e"}
---
Objectif : Pastille dans la barre latérale : liste projet/branche, durée, dernière visite, Arrêter, Tout arrêter ; limite expliquée quand on la touche.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : tks2.

Gelé jusqu'à la 0.2.0 (stabilisation).
