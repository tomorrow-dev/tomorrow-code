---
id: 0028
title: "Intégrations dev : contrat fournisseur et adaptateurs"
status: accepted
spec: 2
paths: ["crates/tmrw-work/src/tracker.rs", "crates/tmrw-tools/src/artifact.rs", "crates/tmrw/src/daemon/"]
---

## Context

Les artefacts (ADR 0027) et les aperçus (ADR 0026) ne sont visibles que sur le tailnet : le serveur tmrw reste
fermé derrière Tailscale, sans Funnel. Montrer une maquette à un client, ouvrir une preview par ticket, suivre un
déploiement après fusion ou créer une base de dev demande aujourd'hui de passer à la main par la CLI de chaque
service. `crates/tmrw-work` sait déjà parler à plusieurs trackers (GitHub, Linear, Jira) derrière un trait commun
(`tracker.rs`) : un service de plus ne touche pas le cœur.

## Decision

- **Rôles couverts :**
  - *Publier, partager* un artefact ou un aperçu : export statique HTML autonome (assets inclus), envoyé chez un
    service, lien à expiration quand le service le permet. Le serveur tmrw reste fermé ; jamais de Funnel.
  - *Preview par ticket* : déploiement de la branche du ticket (Netlify, Vercel, Cloudflare Pages, GitHub
    Pages…), lien sur la fiche.
  - *Livraison* : fusion → déploiement de prod surveillé (statut, logs, rollback).
  - *Ressources du projet* : bases de dev par ticket (branches Supabase, Neon), variables d'environnement et
    secrets, issues et PR GitHub (en lien avec les trackers de `tmrw-work`).
- **Authentification : les CLI déjà connectées.** tmrw réutilise `gh`, `netlify`, `vercel`, `wrangler`,
  `supabase`, `flyctl`, `railway`, `render`, `aws`… Il détecte celles qui sont installées et connectées ; sinon il
  propose la commande de login. Aucun jeton stocké par tmrw.
- **Architecture : contrat fournisseur + adaptateurs.** Un contrat commun (publier un fichier, déployer un
  dossier, statut, logs, supprimer, lien) et un adaptateur par service, chacun déclarant les rôles qu'il couvre.
  Détection par projet (`netlify.toml`, `vercel.json`, `wrangler.toml`, `supabase/`, `fly.toml`,
  `.github/workflows`…). Un nouveau service = un adaptateur, sans toucher le cœur, comme les trackers.
- **Services visés :** GitHub (Pages, Actions, releases), Netlify, Vercel, Cloudflare (Pages, R2, Workers),
  Supabase, Neon, AWS S3/CloudFront, Fly.io, Render, Railway, registre Docker.
- **Pas d'hébergeur par défaut en v1 :** l'export téléchargeable vient d'abord ; un hébergeur ne sert que s'il
  est détecté ou choisi.
- **Ordre de livraison** (après v0.1.16 et les Aperçus) : panneau à onglets et artefacts de session (ADR 0027) →
  maquettes → contrat fournisseur et export téléchargeable → premiers adaptateurs (Netlify, Vercel, Cloudflare,
  GitHub Pages) → previews par ticket → livraison surveillée → Supabase, Neon et le reste.

## Consequences

- Rien à configurer ni à sécuriser côté tmrw pour les secrets : la personne reste maîtresse de ses sessions CLI ;
  en contrepartie, une CLI absente ou déconnectée désactive le rôle, avec la commande à lancer.
- Le contrat doit rester assez petit pour qu'un adaptateur tienne en un fichier ; un rôle qu'un service ne
  couvre pas est déclaré, pas simulé.
- La page Livraison (spec web § 5.10) gagne le suivi du déploiement ; la fiche ticket, le lien de preview.
- Ferme la question ouverte de l'ADR 0026 (aperçus hors tailnet) : on partage un export, jamais le serveur.
