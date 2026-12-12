---
id: 0021
title: "Espaces de travail Tomorrow Source pour les sous-agents"
status: accepted
spec: 1
paths: ["crates/tmrw-core/src/subagent.rs", "crates/tmrw-workspace/**", "Cargo.toml"]
---

## Context

Les tâches parallèles tournent dans des worktrees Git : chaque worktree refait son build (sccache
ne sert qu'une part des compilations, son cache dépend des chemins) et pèse jusqu'à 20 Go. Tomorrow
Source mesure sur ce dépôt 1,8× plus rapide et −84 % de disque à deux agents (bench 0013), 7,4× et
−9 % de tokens sur un projet Rust plus petit (bench 0012).

## Decision

- **Liaison** : les crates `tsrc-ws`, `tsrc-integrate`, `tsrc-config` en dépendance git épinglée
  (`rev` fixé, montée explicite). Pas de binaire `tsrc` à installer.
- **Périmètre** : sous-agents et tâches parallèles. Chacun reçoit un workspace overlayfs au même
  chemin, sur le build chaud partagé ; ses outils s'exécutent dans le namespace. La session
  principale reste dans le clone.
- **Intégration** : l'agent intègre lui-même par `tsrc integrate` (rebase, conflits résolus dans sa
  session, vérification, merge sous verrou).
- **Config** : `tsrc.toml` lu tel quel ; absent, tmrw en propose un d'après le projet (cargo, pnpm).
- **Build chaud** : réchauffé en fond, sous `nice`, par le daemon dès que `main` ou une clé de couche
  change.
- **Repli** : sans espaces de noms utilisateur (macOS, Windows, noyau restreint), worktree Git ; une
  ligne grisée dit pourquoi, la session continue.

## Consequences

Les versions de tmrw et de Tomorrow Source sont couplées. Le renommage d'un dossier de la base passe
par la bascule FUSE de `tsrc-ws`, à faire par l'outil sans que l'agent le demande.

## Amendement du 2026-12-12 : les outils s'exécutent dans l'espace

L'overlay n'existe que dans l'espace de noms de montage de `tsrc-ws` ; vu de l'hôte, il n'est atteignable que par
`/proc/<pid>/root/…`, que la résolution des chemins (`WorkingDirs`, politique, bac à sable) ramène à la racine de
l'hôte. Décision : un helper tenu dans l'espace exécute tous les outils du sous-agent (Bash, Read, Edit, Write,
Glob, Grep) ; les chemins y sont réels, la politique et le bac à sable gardent leur résolution, sans exception de
sécurité. Pas de chemins `/proc` acceptés par tmrw. En attendant, le repli sur worktree est silencieux quand la
machine supporte Tomorrow Source ; la ligne grisée ne paraît que si la machine ne le permet pas.

Activation (décision du 2026-12-12) : ce chemin est **désactivé par défaut**, derrière le réglage
`worktree.tomorrowSource: true` (`.tmrw/tmrw.jsonc`, section `worktree`). Sans lui, les sous-agents isolés prennent
le worktree Git exactement comme avant. Il passera actif par défaut quand le bac à sable dans l'espace et
l'intégration par `tsrc integrate` seront livrés.
