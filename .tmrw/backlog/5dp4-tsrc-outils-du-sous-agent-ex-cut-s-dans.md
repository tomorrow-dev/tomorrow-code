---
id: 5dp4
title: "tsrc : outils du sous-agent exécutés dans l'espace"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
ADR 0021, amendement du 2026-12-12. Helper tenu dans l'espace (hold + exec), proxy des outils Bash/Read/Edit/Write/Glob/Grep, politique et sandbox inchangées. Masquer la ligne de repli quand la machine supporte tsrc (déjà le cas en attendant). Vérifier les tâches parallèles des workflows. Cgroups à demander à tsrc.