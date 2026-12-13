---
id: jjpv
title: "Pilote · en autopilote (merge auto), les livraisons restent en test : fichiers non suivis du projet comptés comme modifications de la personne"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
VPS 2026-12-13 19:50 : textstat (level autopilot, merge auto) a 4 éléments en test (gz7d, kanr, sjf2, thx6), branches prêtes, rien fusionné depuis 14:51 ; feux attend thx6. Hypothèse forte : review::dirty_files compte les fichiers non suivis du dossier du projet (.tmrw/backlog/, .tmrw/tmrw.local.jsonc ; notes-cli et brained idem) et autonomy.rs ~1850 demande alors à la personne. Les fichiers non suivis ne bloquent pas une fusion locale ; .tmrw/ jamais. Vérifier sur le journal, corriger, scénario. Priorité maximale : c'est ce qui arrête l'autopilote.

Cause réelle (journal du VPS, 2026-12-13) : ni le dépôt ni les fichiers non suivis. Les décisions de fusion 1032, 1037, 1038 et 1039 attendent avec hold « waits for your validation (a project that has not earned it yet) » (review::HOLD_TRUST, D4a). ~/.config/tmrw/tmrw.jsonc n'a ni projects."/home/sam/work/textstat".level ni .merge (seul brained est en autopilot/auto) : trust::merges_alone est faux, chaque livraison attend « Je valide ». dirty_base ignore déjà les non suivis (--untracked-files=no) et .tmrw/. Livré : scénarios 41 (les non suivis, y compris .tmrw/, ne retiennent pas une fusion locale) et 42 (sans level, la fusion attend ; en autopilot, elle part seule). Reste un choix produit, suivi à part.
