---
id: 5kda
title: "Aperçus 1/9 : détection et recette `run.*`"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzb
criteria:
  - {"text": "Chaque détecteur de la table reconnaît son projet type (fixtures) et rend commande, port et type", "proof": "cargo test -p tmrw-config run::"}
  - {"text": "`run.*` invalide est refusé avec le champ fautif ; une recette écrite l'emporte sur la détection", "proof": "cargo test -p tmrw-config run::"}
---
Objectif : Table extensible de détecteurs (package.json dev/preview/build, Vite, Next, Astro, Django, Rails, Phoenix, Go, cargo run, Hugo, Expo) qui rend commande, port, type ; lecture et écriture de `run.dev|build|preview|demo|port|env` dans `.tmrw/tmrw.jsonc`, la recette écrite prime.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Gelé jusqu'à la 0.2.0 (stabilisation).
