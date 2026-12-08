---
id: 0020
title: "Minimalisme : rien au repos"
status: accepted
spec: 2
paths: ["crates/tmrw-tui/**", "crates/tmrw-core/src/gauge.rs", "crates/tmrw-web-types/**", "web/app/**"]
---

## Context

L'inventaire du 2026-12-08 a relevé environ 110 textes persistants ou ambiants dans le TUI et le
web : jauges à 0 %, `rien n'attend`, `Fait : rien`, badge du mode par défaut, rappels de touches,
version, compte à 100 %, astuces sous le spinner. Ils occupent l'écran sans rien apprendre à la
personne, et noient ce qui compte quand quelque chose arrive.

## Decision

Règle validée : **rien au repos, jamais d'état vide ; une information ambiante ne s'affiche qu'au
franchissement d'un seuil ou en réponse à une action.** Elle vaut pour le TUI et le web.

- **Jauges** (contexte, fenêtres de quota, compte, panneau latéral, pied du web) : masquées sous
  70 %, sauf si le rythme d'une fenêtre avertit. Le niveau de rythme (`PaceLevel`, formule de
  syacode) est calculé par le cœur (`WindowPace::level`, `WindowPace::alarming`) et exposé au web
  (`QuotaPace.level`) ; les hôtes dessinent, ils ne décident pas.
  - `error` : fenêtre refusée, ≥ 90 %, ou deux fois plus vite que le temps passé au-delà de 50 %.
  - `warning` : ≥ 80 %, ou 1,5 fois plus vite au-delà de 30 %. Sous 10 % de la fenêtre écoulée, le
    rythme n'est pas jugé.
- **`/usage`** : une ligne par fenêtre, `5h ███████░░░░|░░░░ 42%  reset 15:40`, où `|` marque la
  part écoulée ; couleur seulement en `warning` ou `error`.
- **Barre d'état** : badge de mode seulement hors du mode par défaut ; pas de rappel
  `(shift+tab…)`, pas de `worktree · branche` hors de `?`, pas de rappel de file pendant un tour ;
  les notes transitoires (brouillon mis de côté, copie) disparaissent à la touche suivante.
- **Zone de saisie** : pas d'astuces (sauf `spinnerTipsEnabled: true`), ligne de plan seulement
  pendant un tour, pas de `(↓ to select)`, pas de nom de session dans le cadre, effort seulement
  s'il diffère du défaut ; `esc to interrupt` au premier tour seulement.
- **Transcript** : pas de lignes d'aide d'accueil, pas de version, pas de ligne d'activité du jour,
  pas de `Resumed session`, pas de compte de fichiers d'instructions. Chaque appel d'outil tient en
  une ligne, tour en cours compris ; diff, sortie et réflexion seulement dans Ctrl+O ; un échec reste
  déplié. Compaction : `── compacted 14:02`.
- **Dialogues** : titre sans liste de touches (sauf touches propres au dialogue) ; pas de « rien »
  (`No plan yet`, `none yet`, `no findings`, `(no output)`).
- **Ce qui reste** : ce qui répond à une commande explicite (`/usage` sans quota, `No match` d'un
  filtre), ce qui attend la personne (question, session en attente, pilote arrêté), les alertes.

## Consequences

- Un test qui affirme un texte retiré est mis à jour pour affirmer son absence.
- Toute nouvelle surface passe la règle avant d'être livrée : quel seuil ou quelle action la fait
  apparaître ?
- Les touches restent découvrables par `?` (TUI), `/help` et l'aide du web.
