---
id: jqe3
title: "Autonomie entièrement visible et pilotable depuis le web (zéro SSH)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
priority: urgent
---
Démo brained du 2026-12-12 : chaque attente a dû être trouvée et débloquée par SSH. Règle : rien ne doit exiger SSH. À livrer, visible et actionnable sur la carte du ticket et dans la ligne « À toi » :
1. Questions du cadrage et demandes de fusion (« Merge the PR? It adds a dependency. ») affichées avec leur titre d'étape (pas « # Task »), réponse en un clic.
2. Une fin normale (question posée, critère livré puis arrêt, redémarrage du daemon) n'est pas un plantage ; le compteur d'échecs repart à zéro après un progrès (autonomy.rs give_back, ATTEMPTS).
3. Le ticket est « En cours » pendant tout son workflow ; étape courante, critères prouvés au fil de l'eau.
4. Pourquoi le pilote attend, en clair : question, fusion, limite en cours, règle premier livrable, ticket orphelin (repris seul au redémarrage).
5. Description du ticket nettoyée après déblocage ; plus de « Blocked: … » périmé.
6. Le workflow builtin:item respecte le modèle par défaut (pas de sonnet imposé).
7. Plus de commit « chore(backlog): update <id> » sur main à chaque changement d'état.
8. Mise à jour du daemon sans couper les sessions.
Fini = une démo d'autonomie complète sans aucun accès SSH.