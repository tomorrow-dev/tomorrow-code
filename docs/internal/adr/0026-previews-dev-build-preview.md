---
id: 0026
title: "Aperçus : dev, build et preview pour tout projet"
status: accepted
spec: 2
paths: ["crates/tmrw-config/src/config.rs", "crates/tmrw-web/src/access.rs", "crates/tmrw-core/src/"]
---

## Context

Voir ce que l'agent a fait demande aujourd'hui de lancer soi-même le serveur du projet, de trouver son port
et de l'ouvrir depuis le téléphone. tmrw n'en connaît que `delivery.preview` (`crates/tmrw-config/src/config.rs`,
`Config::delivery_preview`) : l'URL fixe d'un aperçu déployé, appelée après une fusion. Rien pour le serveur de
dev d'une branche, ni pour un projet sans déploiement.

Le 2026-12-13 au matin, un `pnpm dev &` lancé par l'agent en arrière-plan empêchait la fin de tour : la tâche
détachée tenait le tour ouvert (corrigé par `57f584424`). Un serveur lancé à la main par l'agent n'a ni port
connu, ni arrêt, ni accès distant ; il faut un aperçu géré par le daemon.

L'interface web est déjà exposée par Tailscale Serve sur le nom de la machine quand Tailscale est là, sinon par
tunnel SSH (`crates/tmrw-web/src/access.rs`, `served_url`, `detect`). Les aperçus suivent le même chemin.

## Decision

- **Recette écrite, détectée d'abord.** Une table extensible de détecteurs, comme la couche devinée de
  tomorrow-source : scripts `dev`/`preview`/`build` de `package.json`, Vite, Next, Astro, Django, Rails, Phoenix,
  Go, `cargo run`, Hugo, Expo… Chaque entrée donne commande, port et type (web, API, mobile, terminal). À défaut,
  l'agent propose une recette, validée une fois par la personne. La recette validée est écrite dans
  `.tmrw/tmrw.jsonc` : `run.dev`, `run.build`, `run.preview`, `run.demo`, `run.port`, `run.env` (variables requises).
  La recette écrite prime sur la détection.
- **Superviseur du daemon.** Les serveurs d'aperçu sont des enfants du daemon, jamais d'un tour d'agent : un
  tour ne reste jamais ouvert pour un aperçu. Lancement à la demande, arrêt après 30 min sans requête, limite de
  N serveurs simultanés (réglable) ; au-delà, refus expliqué avec la liste des aperçus à arrêter.
- **Cas v1.** Dev avec rechargement à chaud sur la copie principale ; aperçu par ticket ou branche, sur son
  worktree ; build puis preview de prod. Non-web : une API montre `/docs` ou son healthcheck et une requête
  d'exemple ; Expo montre un QR ; une CLI, une lib ou un TUI ont « Essayer » = `run.demo` dans un terminal en
  lecture seule, sinon les tests ; rien à montrer : pas de bouton.
- **Exposition.** Le daemon ouvre un port proxy par aperçu : l'app est servie à la racine (pas de préfixe de
  chemin qui casse les liens), le websocket du HMR est relayé, l'authentification du daemon est devant. Quand
  Tailscale est là, le port est publié par Tailscale Serve sur le nom de la machine ; sinon tunnel SSH, comme
  l'interface. Jamais d'exposition publique (Funnel) d'un aperçu.
- **Entrées.** Bouton « Aperçu » sur le projet et sur la fiche ticket ; `tmrw preview` et `/preview` ; un outil
  de l'agent qui lance l'aperçu géré et rend URL et capture. L'agent ne lance plus de serveur en `&`.
- **UX.** Bouton à états (Lancer → Démarre… → Ouvrir ↗ → Arrêté) et menu (Dev / Build prod, Copier le lien, QR,
  Journal, Arrêter) ; premier lancement qui montre la recette détectée ; échec lisible avec son action ;
  panneau intégré sur desktop, plein écran sur téléphone ; pastille « N aperçus » dans la barre latérale ;
  carte « Aperçu prêt ↗ » dans la conversation. Détail : spec web § 6.5.

## Consequences

- `delivery.preview` reste l'aperçu déployé après fusion ; l'aperçu géré couvre tout ce qui précède la fusion.
  Les deux s'affichent au même endroit, le déployé marqué comme tel.
- Le daemon garde des processus longs : leur coût entre dans la limite de N et dans la garde de mémoire.
- Un projet dont la détection se trompe coûte une validation ; la table s'étend sans changer le reste.
- Ouvert : aperçus partagés hors tailnet (lien signé à durée courte), à décider sur demande.
