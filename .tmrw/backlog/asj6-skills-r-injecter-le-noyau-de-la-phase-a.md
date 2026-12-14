---
id: asj6
title: "Skills : réinjecter le noyau de la phase après une compaction"
status: todo
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
priority: high
---
w5wv injecte le noyau de la skill de la phase (tomorrow.method) dans la tâche de l'étape, donc une fois par session. Après une compaction, seuls le résumé, les faits et le contexte projet restent (tmrw-core/src/context.rs:11) : le noyau se perd sur les longues étapes. ADR 0025 demande une injection par session ou par compaction.

Ordre décidé le 2026-12-14 : 1) ADR 0025 (skills), 2) pilote testé et itéré en local, 3) lot tsrc du pilote. Attention forte aux tokens.
