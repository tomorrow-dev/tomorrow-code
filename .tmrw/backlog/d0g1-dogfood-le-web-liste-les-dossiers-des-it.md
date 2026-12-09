---
id: d0g1
title: "Dogfood : le snapshot du web liste les dossiers de travail des items comme des projets, et les sessions d'un item n'ont pas de `ticket`."
status: done
milestone: usage-quotidien-premium
rank: zzzo
criteria:
  - {"text": "`projects` du snapshot ne contient que les dossiers du registre, jamais `.tmrw/worktrees/*` ; les sessions restent rattachées à leur projet"}
  - {"text": "`sessions[].ticket` porte l'item que la session de l'exécuteur travaille (`--ticket`)"}
  - {"text": "`bench/autonomy-dogfood.sh` le vérifie sur le snapshot"}
---
Trouvé par `bench/autonomy-dogfood.sh` (2026-12-09) : après quatre items, le snapshot liste cinq projets (le dossier et quatre dossiers `.tmrw/worktrees/<id>-<slug>`), car `projects` vient des `cwd` des sessions (`daemon/web.rs`, boucle des cartes). La carte du backlog n'en lit plus ces dossiers (corrigé), mais le sélecteur de projet du web les montrerait, et les dix sessions ont `ticket: null`, donc la carte ne relie pas un item à ses sessions.
