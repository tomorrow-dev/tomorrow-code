---
id: xaae
title: "Pilote · après un Fix, les captures (Show) ne sont pas refaites"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzznm
---
Une étape d interface renvoyée au travail (relecture qui bloque, preuve rouge) garde les captures de sa première tentative : le moteur ne prend que celles qui manquent (take_captures) et Show est sauté quand args.fix est posé. La preuve visuelle montre alors le code d avant la correction. Les captures doivent être refaites sur le code corrigé.