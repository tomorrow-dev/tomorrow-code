---
id: z3di
title: "Vitesse perçue mesurée : première saisie ≤ 50 ms, aucun spinner de plus de 300 ms sans texte, ouverture de session instantanée, flux sans saccade ; le web en banc aussi."
status: done
milestone: usage-quotidien-premium
rank: zzu
---
Preuve : `bench/perf.sh` mesure `tui.first_frame_ms`, `tui.open_ms`, `tui.stream_p99_ms` (base refaite) ; `pnpm -C web/app e2e:spinners` vert.
