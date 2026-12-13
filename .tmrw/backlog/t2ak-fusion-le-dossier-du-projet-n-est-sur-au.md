---
id: t2ak
title: "Fusion : « le dossier du projet n'est sur aucune branche » redemandé sans fin à la personne"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
khto étape 8 (nœud 1959, brained, 2026-12-13 11:39-12:37) : la personne a répondu « Fusionner » 8 fois, chaque fois la fusion échoue sur « the project folder is not on a branch to deliver into » (crates/tmrw/src/daemon/review.rs merge_locally, checkout_of(root) sans branche) et Executor::merge redemande la même question (autonomy.rs, bras dirty/ask_merge). La personne ne peut rien y faire depuis « À toi » : la cause (HEAD détaché ou opération git en cours dans le dossier du projet) doit être nommée et réglée, ou la question ne pas revenir à l'identique. Phase de stabilisation 0.2.0.