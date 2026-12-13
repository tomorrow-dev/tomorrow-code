---
id: 4n5y
title: "Web: un seul registre d'actions pour menus, appui long, bouton ⋯ et palette"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzy
---
Chaque type d'objet déclare ses actions une fois ; clic droit, appui long, ⋯ et palette tirent les mêmes entrées. Migration des menus existants puis nouveaux endroits (barre latérale, session, Travail, Journal...).

Gelé jusqu'à la 0.2.0 (stabilisation).

Reste :
- Écran Travail en complément : rangée « À toi », en-têtes de colonnes (nouveau, trier, tout replier), jalons, frise, graphe, critères et étapes de la fiche ticket ; « ⋯ » sur les cartes.
- Panneau de session : menu des fichiers modifiés (ouvrir, voir le diff, copier le chemin).
- Relancer un outil depuis son bloc : pas de commande daemon.
- Basculer de compte depuis le menu compte : `switch_account` demande le compte actif, que le snapshot ne donne pas.
- Session archivée : les sessions vivantes du Vue ne lisent pas `archived_at` du journal (seuls le journal et les listes CLI la cachent).
