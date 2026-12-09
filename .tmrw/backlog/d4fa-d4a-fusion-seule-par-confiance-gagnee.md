---
id: d4fa
title: "D4a : défaut `safe` pour un projet neuf, offre « Fusionner seul dans <projet> ? » au dixième succès d'affilée."
status: done
milestone: phase-2-fin-de-t1-t2-et
rank: zzzzzzzzzzzzm
criteria:
  - {"text": "Un projet neuf demande avant chaque fusion ; un projet qui avait déjà des PR garde la fusion seule", "proof": "cargo test -p tmrw trust::"}
  - {"text": "Dix livraisons fusionnées d'affilée font proposer la fusion seule ; Accepter écrit `projects.<chemin>.merge: auto`, refuser repousse de 10", "proof": "cargo test -p tmrw trust::"}
---
Fait le 2026-12-09, décision dans `docs/internal/decisions.md` (« D4a et P17 »). Code : `crates/tmrw/src/daemon/trust.rs`, `InboxKind::Trust`, `Journal::deliveries_of`, `SettingsStore::project_merge`.
