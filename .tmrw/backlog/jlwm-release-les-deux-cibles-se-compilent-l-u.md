---
id: jlwm
title: "Release : les deux cibles se compilent l'une après l'autre sur une machine de 16 Go"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
v0.1.16 (2026-12-13) : les rustc finaux x86_64 et aarch64 en profil dist tournent en parallèle (≈ 2,5 + 5 Go), la machine swappe et chacun traîne plus de 10 min ; en série, x86_64 a fini en 1 min. release.sh doit compiler les cibles en série quand la mémoire ne suffit pas.