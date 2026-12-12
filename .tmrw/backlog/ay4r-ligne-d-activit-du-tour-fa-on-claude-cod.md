---
id: ay4r
title: "Ligne d'activité du tour façon Claude Code (TUI + web)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Au-dessus de la saisie : '✻ <Verbe>… (22s · ↓ 2.1k tokens · thought for 1s)'. Verbe traduit (liste FR), nouveau verbe à chaque étape du tour (appel modèle / outil) ; aujourd'hui un verbe par tour et aucun hors anglais (crates/tmrw-tui/src/spinner.rs:232). Temps écoulé au fil de l'eau, tokens reçus en direct (deltas, pas fin de message), durée de réflexion. Animation respectant prefersReducedMotion. Même rendu dans web/app (lot TUI → web).