---
id: zimk
title: "Tickets et outil externe : un propriétaire par information (approche hybride)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
field.decision: "Linear et Jira : marque en texte visible « [tmrw] » en tête du commentaire (un commentaire HTML n'y survit pas), retrouvée à chaque écriture, aucun id stocké. Recommandé, réversible."
field.reste: "Livré : c0a6c0d9c (résumé GitHub). Tranches : 1) Linear tient un commentaire résumé ; 2) Jira tient un commentaire résumé ; 3) l'autopilot pousse le résumé et ferme l'issue à la livraison ; 4) migration explicite « Importer et faire de tmrw la référence » (tmrw backlog import depuis la source distante) ; 5) PR par ticket décrite depuis la fiche."
---

ADR 0023 : sans outil externe, .tmrw/backlog fait foi ; avec GitHub/Linear/Jira, l'outil fait foi sur le « quoi » (existence, titre, description, assigné, étiquettes, ouvert/fermé) et tmrw sur le « comment » (fiche, critères et preuves, décisions, étapes, coût) ; commentaire résumé tenu à jour sur l'issue et fermeture à la livraison ; réponses dans tmrw ; migration « tmrw référence » explicite par projet ; une PR par ticket si le projet travaille en PR, décrite depuis la fiche.
