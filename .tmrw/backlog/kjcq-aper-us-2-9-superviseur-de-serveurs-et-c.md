---
id: kjcq
title: "Aperçus 2/9 : superviseur de serveurs et cycle de vie"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzc
criteria:
  - {"text": "Un aperçu inactif 30 min s'arrête ; le N+1-ième est refusé avec la liste des actifs", "proof": "cargo test -p tmrw preview::supervisor"}
  - {"text": "Un tour d'agent se termine pendant qu'un aperçu tourne", "proof": "cargo test -p tmrw-core turn_ends_with_preview"}
---
Objectif : Serveurs d'aperçu enfants du daemon, jamais d'un tour : lancement à la demande, état Démarre/Prêt/Arrêté/Échec, journal, arrêt après 30 min sans requête, limite de N simultanés avec refus expliqué ; échec lisible (variable de `run.env` manquante).

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : 5kda.

Gelé jusqu'à la 0.2.0 (stabilisation).
