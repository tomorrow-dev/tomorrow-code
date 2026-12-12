---
id: 0023
title: "Autopilot du projet et mode de la session : deux notions, deux noms"
status: accepted
spec: 5
paths: ["crates/tmrw-config/**", "crates/tmrw/src/daemon/**", "crates/tmrw/src/session/**", "crates/tmrw-tui/**", "web/app/**"]
---

## Context

« Autonomie », « pilote », les niveaux `validate_all` / `validate_deliveries` / `autopilot` et le mode `auto`
d'une conversation se confondent. Démo brained du 2026-12-12 : un projet resté en `validate_deliveries`
attendait des réponses invisibles.

## Decision

- **Mode de la session** : ce que l'agent fait sans demander dans une conversation. Noms de Claude Code :
  Demander · Accepter les modifications · Auto · Plan, dans la pastille de la session. Les mots Careful,
  Balanced et Hands-off disparaissent ; « Auto » ne désigne rien d'autre.
- **Autopilot du projet** (remplace « Autonomie » et « pilote » dans l'interface) : interrupteur On/Off par
  projet, éteint par défaut. Allumé, un réglage : « Je valide chaque livraison » ou « Livraison
  automatique » ; une décision irréversible ou une dépendance ajoutée demande toujours. Remplace les niveaux
  `validate_all` / `validate_deliveries` / `autopilot` (lus encore à la migration).
- **Tickets** : toujours disponibles ; on les crée librement dans le Tableau (Travail, toujours visible dans
  la navigation). Autopilot éteint, ils attendent ; « Démarrer » sur un ticket ouvre une session dédiée
  (cadrage puis exécution) qu'on suit comme une conversation.
- **Ce que sait l'agent** : deux lignes stables, fixées au début de la session (cache intact) —
  `Session mode: <mode>` et `Autopilot: off|on (<validation>)`. En session directe, il propose en une ligne
  de créer des tickets quand le travail dépasse la session ; il n'en crée pas sans accord.
- **Création de projet** : directe (formulaire unique, backlog `zwc2`) ; l'Autopilot s'allume ensuite,
  depuis le projet ou une session (« Passer en Autopilot »).

## Consequences

Renommage dans le TUI, le web, la CLI (`tmrw pilot` garde son nom en alias de `tmrw autopilot`), la config
et les textes du prompt. Les projets existants en `autopilot` gardent l'Autopilot allumé en livraison
automatique ; les autres l'ont éteint.
