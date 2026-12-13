---
id: 1o2c
title: "Intégrations 2/7 : export téléchargeable d'un artefact ou d'un aperçu"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzji
criteria:
  - {"text": "L'export s'ouvre hors ligne sans requête externe", "proof": "cargo test -p tmrw-tools artifact_export"}
  - {"text": "Le bouton Télécharger rend le fichier", "proof": "pnpm -C web/app e2e"}
---
Objectif : « Télécharger » produit un HTML autonome (assets inclus) pour un artefact ou un build d'aperçu, sans hébergeur.

ADR 0028, spec web § 6.7. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : vxqs.

Gelé jusqu'à la 0.2.0 (stabilisation).
