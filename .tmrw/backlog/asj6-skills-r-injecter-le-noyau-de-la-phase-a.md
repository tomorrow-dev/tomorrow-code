---
id: asj6
title: "Skills : réinjecter le noyau de la phase après une compaction"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
w5wv injecte le noyau de la skill de la phase (tomorrow.method) dans la tâche de l'étape, donc une fois par session. Après une compaction, seuls le résumé, les faits et le contexte projet restent (tmrw-core/src/context.rs:11) : le noyau se perd sur les longues étapes. ADR 0025 demande une injection par session ou par compaction.