---
id: h52i
title: "Intégrations 6/7 : bases de dev par ticket (Supabase, Neon) et variables"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjm
criteria:
  - {"text": "Une branche de base est créée, injectée puis supprimée (CLI simulées)", "proof": "cargo test -p tmrw-work db_branch"}
---
Objectif : Un ticket peut recevoir une branche de base Supabase ou Neon, ses variables d'environnement injectées dans son worktree et son aperçu ; branche supprimée à la clôture.

ADR 0028. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : 1hw1.

Gelé jusqu'à la 0.2.0 (stabilisation).
