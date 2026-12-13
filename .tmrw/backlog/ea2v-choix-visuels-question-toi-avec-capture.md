---
id: ea2v
title: "Choix visuels : question « À toi » avec capture par option et maquette HTML ouvrable"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Un choix entre maquettes passe par l'outil de question ; chaque option porte sa capture (tmrw capture, 1440 et 390) et un lien « Ouvrir la maquette » servi par le daemon depuis le worktree, en lecture seule. Petit dégel de l'ADR 0027. Décision de l'utilisateur du 2026-12-13 (ol55 étape 4/8 : 3 directions de DA proposées en texte, maquette.html invisible depuis le web).
Précision (2026-12-13) : réutiliser l'outil Artifact existant (crates/tmrw-tools/src/artifact.rs, pages servies à /a/<id>, table artifact_versions) au lieu de servir le worktree : la consigne d'étape et le skill design doivent dire « publie chaque maquette avec Artifact et pose le choix avec l'outil de question, chaque option liée à son artefact » ; vérifier que l'outil est actif dans les sessions du pilote (réglage enableArtifact) ; relier l'artefact à sa session et son ticket (ADR 0027, point « les artefacts portent session et ticket »).
