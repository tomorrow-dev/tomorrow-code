---
id: 3pwd
title: "Boucle : retirer la règle « un critère par session » du workflow d'étape"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
214 prompts Implement disent « Take the first criterion that does not pass, meet it, commit, then stop » alors que le workflow ne lance Implement qu'une fois (médiane 5 critères) ; 39 sessions s'arrêtent après un critère, le reste retombe sur Review/Fix/reprise. autonomy.rs ~2602 (milestone). Analyse des sessions réelles du VPS (2026-12-09 → 13 : 412 $, 2 474 sessions), rapport et requêtes de re-mesure dans /tmp/vps-analysis/scripts/ sur la machine de l'utilisateur ; décision de l'utilisateur du 2026-12-13.