---
id: sldi
title: "P1. Design system : jetons (couleurs d'état uniques partout, espacements, rayons, ombres, Inter + JetBrains Mono embarquées, icônes Lucide), composants (ligne, carte, bouton, badge d'état, barre de progression, feuille mobile, palette Ctrl+K), états vides, squelettes stables, erreurs ; clair et sombre. Banc de captures de référence et test « DOM au repos » (aucune mutation sans événement) dans `e2e`."
status: done
milestone: phase-2-fin-de-t1-t2-et
rank: zzzzzzzu
---
Section: Pilotage du développeur non technique (prioritaire, décision du 2026-12-08)
Preuve : jetons `--sp-*`, `--radius*`, `--shadow-*` dans `web/app/src/styles.css` et utilisés par toutes les feuilles ; `pnpm -C web/app check` et `e2e:overflow` verts.
