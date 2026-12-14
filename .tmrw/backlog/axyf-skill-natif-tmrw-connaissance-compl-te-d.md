---
id: axyf
title: "Skill natif tmrw : connaissance complète de tmrw, noyau + références générées (ADR 0025)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
milestone: "0.2.0"
priority: high
---
Réécrire crates/tmrw-tools/src/skill/bundled/tmrw. Le noyau, d'environ 80 lignes au format ADR 0025, donne la carte des capacités et dit quand utiliser quoi : outils Ticket, Review et Verify, workflows, pilot, sous-agents, mémoire, /context, /skill-doctor. Ajouter une référence par sous-système : sessions et sous-agents, pilot et autonomie, backlog, roadmap, workflows, hooks, réglages et skillOverrides, tomorrow.*, contexte, coût et compaction, comptes et quotas, MCP, sandbox et politique, Tomorrow Source, web et API /api/v1. Les parties factuelles sont générées au build depuis le code et le --help (CLI, outils, réglages, champs tomorrow.*, OpenAPI). Un test échoue si une commande, un outil ou un réglage manque. Les skills intégrés backlog et roadmap deviennent des références de tmrw. Fini : test de dérive vert, le noyau tient en moins de 2k tokens, un banc de 20 questions sur tmrw est réussi sans lire le code.

Ordre décidé le 2026-12-14 : 1) ADR 0025 (skills), 2) pilote testé et itéré en local, 3) lot tsrc du pilote. Attention forte aux tokens.
