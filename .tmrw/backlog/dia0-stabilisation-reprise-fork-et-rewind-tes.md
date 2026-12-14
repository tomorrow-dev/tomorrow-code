---
id: dia0
title: "Stabilisation : Reprise, fork et rewind — test e2e + correction des défauts"
status: todo
rank: zzzpf
criteria:
  - {"text": "`--resume`, fork et `/rewind` sur une session qui a modifié des fichiers : historique intact, fichiers restaurés, aucun instantané ne bloque un outil plus de 3 s.", "proof": "cargo test -p tmrw --test resume"}
  - {"text": "Chaque défaut trouvé est corrigé avec son test, et le test tourne dans la garde (nightly)", "proof": "cargo test -p tmrw --test resume"}
milestone: "0.2.0"
priority: normal
---
Objectif : `--resume`, fork et `/rewind` sur une session qui a modifié des fichiers : historique intact, fichiers restaurés, aucun instantané ne bloque un outil plus de 3 s.

Défauts : 23aa, 331e1777e, 98fca11c6. Inventaire : docs/internal/stabilization.md. Phase de stabilisation 0.2.0 (décision du 2026-12-13).

Reprise : un test e2e commencé le 2026-12-13 (crates/tmrw/tests/resume.rs, docs/internal/stabilization.md) est sauvegardé dans ~/.cache/tmrw-work/handoff-patches/slot5-dia0-resume.patch, non vérifié.
