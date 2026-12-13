---
id: 97y6
title: "Intégrations 3/7 : adaptateurs Netlify, Vercel, Cloudflare Pages, GitHub Pages"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjj
criteria:
  - {"text": "Chaque adaptateur construit les bonnes commandes CLI et lit le lien rendu (CLI simulées)", "proof": "cargo test -p tmrw-work adapters"}
---
Objectif : Premiers adaptateurs du contrat via netlify, vercel, wrangler et gh ; « Publier… » envoie l'export et rend le lien, à expiration quand le service le permet.

ADR 0028, spec web § 6.7. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : 1o2c.

Gelé jusqu'à la 0.2.0 (stabilisation).
