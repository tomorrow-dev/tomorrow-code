---
id: i6kq
title: "tsrc : instantanés et couches chaudes dans le projet, sans ménage"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
HOME = <projet>/.tmrw/tsrc (crates/tmrw-workspace/src/tsrc.rs) : snapshots/<sha> par commit de HEAD, warm/ et workspaces/ vivent dans le dépôt de l'utilisateur, non ignorés par git (cf. d97fb76b1 qui a sorti les worktrees d'agent vers les données de tmrw). Les snapshots ne sont jamais supprimés (seul warm/ a un gc LRU 4) : un instantané complet par commit de main s'accumule. Les mettre sous les données de tmrw et nettoyer les snapshots qu'aucun espace ni couche n'utilise.