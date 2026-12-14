---
id: 62uf
title: "Relances de la passe de vérification : vérifier le journal, plafonner si elle boucle"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---

Constat (journal de Sam, 2026-12-13) : aucune boucle. 201 runs de workflow, 163 appels Verify, jamais plus d'un par run (clé `(run_id, position)`). Pour le node 1967, une seule passe Verify (session 7cecd8b3, lancée à 09:43, après Implement 38db7eb5 de 09:34). Le « 7 s / 8 min » venait du compteur web parti du début de l'étape, pas d'une relance. Les relances de nodes (551 : 5 essais) sont des tentatives de l'étape entière, déjà plafonnées par le chemin existant. Pas de plafond ajouté.
