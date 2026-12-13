---
id: vxqs
title: "Intégrations 1/7 : contrat fournisseur et détection des CLI"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzjh
criteria:
  - {"text": "La détection trouve services et CLI connectées sur des projets d'exemple et propose la commande de login sinon", "proof": "cargo test -p tmrw-work provider"}
  - {"text": "Réglages › Intégrations liste les CLI et leurs rôles", "proof": "pnpm -C web/app e2e"}
---
Objectif : Contrat commun (publier un fichier, déployer un dossier, statut, logs, supprimer, lien) avec rôles déclarés par adaptateur ; détection par projet (netlify.toml, vercel.json, wrangler.toml, supabase/, fly.toml, .github/workflows) et des CLI installées et connectées ; aucun jeton stocké ; Réglages › Intégrations.

ADR 0028, spec web § 6.7. Même logique que `crates/tmrw-work/src/tracker.rs`. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : bslj.

Gelé jusqu'à la 0.2.0 (stabilisation).
