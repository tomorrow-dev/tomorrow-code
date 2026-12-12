---
id: 0022
title: "Tickets : cadrage natif, quatre colonnes et « À toi », porte par la fiche"
status: accepted
spec: 5
paths: ["crates/tmrw-work/**", "crates/tmrw-core/**", "crates/tmrw-web/**", "web/app/src/pages/backlog/**"]
---

## Context

Un ticket demande aujourd'hui de prompter un agent pour avancer. La spec 4 limite l'écran à trois colonnes et
interdit tout nouveau statut. L'objectif : créer un ticket suffit ; il est cadré sans surprise, découpé, exécuté
et prouvé, l'humain ne venant que pour décider.

## Decision

- Tableau à quatre colonnes : Idées (`proposed`), À cadrer (`framing`, nouveau), En cours (`ready` nouveau, en
  grisé en haut, puis `doing`, `blocked`), Fini (`done`). Une ligne « À toi » épinglée regroupe ce qui attend la
  personne et remplace la file de décision. Déplacer une carte vaut décision. Remplace la règle « 3 colonnes,
  aucun statut ajouté » de la spec 4.
- Le ticket reste l'unité visible ; les sous-tâches sont de vrais sous-tickets.
- Cadrage natif dans tmrw ; un skill peut remplacer la méthode, pas le contrat de fiche (spec 5 § 4). Le harnais
  ne raisonne pas en taille : il lit `decisions` et `review`.
- Porte : sans décision ouverte ni validation demandée, `ready` automatiquement (haut d'En cours').
- Silence : une décision réversible prend sa recommandation après le délai du projet (2 h) ; irréversible,
  produit, production ou données attendent toujours.
- Une question existe une fois, visible dans le ticket, la session et la ligne « À toi » ; on y répond aussi depuis une notification ou un mail.
- À chaque étape, l'agent peut invoquer tout skill activé sur le projet, chargé à la demande et tracé dans la
  fiche ; les questions d'un skill passent par le ticket, ses règles de processus cèdent à la fiche (spec 5 § 4 bis).
- Idées ne consomme aucun token, sauf la détection de doublons.
- Tout état est poussé en temps réel (spec 5 § 7).

## Consequences

Deux statuts s'ajoutent au format (à garder rétrocompatible : un lecteur ancien doit les lire comme `todo`). Le pilote gagne
une étape de cadrage avant `todo → doing`. Le budget de simplicité de la spec 4 est à recompter avec quatre
colonnes et la ligne « À toi ».
