---
id: wrqg
title: "Livraison · une étape fusionnée qui contient du travail ajouté après coup est supprimée sans archive"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
clear_steps (z3bv, bb5c8b64c) et la purge des étapes fusionnées suppriment la branche et le worktree d une étape à l état Done sans regarder son contenu. Si des commits ont été ajoutés sur sa branche après la fusion (reprise à la main, agent qui a continué), ils sont perdus. Une étape fusionnée dont la branche porte des commits absents de main doit être archivée sous refs/archive/ avant sa suppression.