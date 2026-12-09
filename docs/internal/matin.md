# Matin du 2026-12-09

Synthèse de la nuit (146 commits sur `main` depuis le 2026-12-08 20 h), d'après `git log` et `a-trancher.md`. Garde complète passée à 06 h-07 h sur `a4011416` plus le commit de formatage.

## 1. Livré

- **Pilotage et backlog** : moteur `.tmrw/backlog` (`dde4fbcc`, `df2ec3ef`, `1aaff84d`), fusion seule avec preuves exécutées (`066b9ecf`), journal de productivité et concurrence adaptative (`d1d67da0`, `22cf9cc8`), nœud PR en script de workflow (`9f0ef334`), workflows `--bg` en nœuds `adhoc` (`d0c54786`), jeton de builds lourds, 2 à la fois (`a98f8a77`), backlog de tomorrow-code importé (`16272fe8`).
- **P12, moteur** : tests ciblés sans preuve de plugin (`026d73c4`), worktrees préparés qui survivent au redémarrage (`39e4c619`) et libérés à l'annulation (`af98d9a9`), mise à jour du daemon sans attendre les tours (`1dd74808`), caches de build inactifs retirés (`ee0bfa7d`).
- **Web, accueil et décisions** : résumé du jour (`ac00d642`, carte d'erreur `814045fd`), décision mobile (`e809c295`), barre « Dis-moi » (`cd8b3684`), navigation Accueil / Roadmap / Réglages (`31706da0`), roadmap proposée (`5cc949a3`), captures par élément (`17e2cc45`).
- **Passerelle et intégrations** : Telegram avec cartes (`0c63d901`), connecteurs de tickets cmd / GitHub Projects / Linear / Jira (`de5ac5c8`, `013ea230`), ressources MCP (`5b48fd8b`), `/model auto` (`f4234c07`), `tmrw update` relance le daemon (`445a568f`).
- **Parité TUI → web** : matrice à 414 faites, 21 remplacées, 67 hors périmètre, 1 à faire (extension VS Code).
- **Audit A1 / A2** : A1-008, 011, 014 à 016, 018, 019, 021, 022, 024, 027 à 040 sauf 029/030 non touchés ici, corrigés ; A1-017 (bandeau « Hors ligne », `667755c4`), A1-020 (`/api/system` qui bloquait 2 s, `0f65e0bf`), 422 des sessions finies (`03915cec`), 401 d'appairage (`a3e163b9`) ; banc `e2e:real` (`604b7eaa`).
- **Dogfood et garde** : `bench/autonomy-dogfood.sh` (`9b441ff1`), lancé par la nightly sans la bloquer (`49f0b0d5`) ; écran TUI dans `bench/perf.sh` (`ba8589a3`) ; pile de 16 Mo pour les tests terminal (`d9d2d317`).

## 2. Reste ouvert

Éléments `.tmrw/backlog` non `done` (8 sur 159) : `3kbx`, `vfu3` (ligne VS Code), `v4ua` (B1 : 3 jours de garde verte), `au5n` (GIF de l'autonomie, capture humaine), `jhk5` (glow-up, goût), `p3fx` (guide VPS sur machine vierge), `s4yh` (9 tâches Rust, `build-host` injoignable), `xut7` (P8, réglages de la décision 6).

- A1-009, 010, 015 à confirmer dans la liste de l'audit, A1-012 (vrai terminal), A1-023, 025, 026 : décisions ci-dessous.
- Connecteurs de tickets : essai réel impossible sans jetons.
- Disque : `/` presque plein, `slot-3/target` à 15 Go ; `sya-dev-01` et `build-host` injoignables.

## 3. Décisions pour toi (par impact)

1. **D4a, défaut de fusion** : garder `fast` ou passer à « Fusionner / Renvoyer » par défaut ? Reco : suivre D4a, défaut `safe`, proposition de fusion seule au dixième succès. Si oui : le comportement de tous les projets existants change ; compteur par projet et entrée d'inbox à construire.
2. **P17, bascule du backlog** : `.tmrw/backlog` seule source ? Reco : oui, `docs/backlog.md` en archive lecture seule.
3. **Disque** : `cargo clean` dans slot-3 ? Reco : oui (15 Go libérés, builds suivants à froid).
4. **B1, ligne VS Code** : attendre un essai (5 min) plutôt que passer à `fait` sur le seul wrapper testé. Reco : attendre ; la ligne passe à `fait`, la bascule B1 est proposée dans l'inbox.
5. **SDK** : publier `@tmrw/sdk` et `tmrw_sdk` à la bascule B1 ? Reco : oui, version alignée sur `tmrw`, org `tomorrow-dev` ; comptes et jetons npm / PyPI à fournir.
6. **P8, contrôle après fusion** : réglage `delivery.check` par projet et URL `delivery.preview` ? Reco : oui, défaut vide.
7. **A1-025 / 026, démarrage lent** : ouvrir le port d'abord avec 503 « démarrage » ? Reco : oui, mesurer avec `bench/perf.sh` avant tout chiffre.
8. **P9, « Annuler » une décision appliquée** : enregistrer l'inverse des actions réversibles ? Reco : oui.
9. **A1-023, installation du service** : proposer pour tout daemon sans service, une fois par appareil, refusable ? Reco : oui.
10. **A1-036** : aucune suggestion tant que l'instance est vide ? Reco : oui, déjà le cas dans le code.
11. **Temps gagné par élément** : max(30 min, 6 × délai machine), à confirmer.
12. **Pilote en mode « Je valide »** : un élément arrête tout le pilote (fusion irréversible) ; voulu par le texte du pilote, à confirmer.

## 4. Risques

- Le « premier retour, 50 sessions à la fois (p95) » de `docs/proofs.md` est à 4013 ms (148 ms avant) alors que `bench/perf.sh check` est vert : mesure faite sous charge (cargo, bancs web en parallèle) ; à refaire machine au repos avant publication.
- Le formatage de trois fichiers du daemon (`review.rs`, `targeted.rs`, `updater.rs`) était rouge sur `main` ; corrigé dans le lot de clôture.
- Aucun essai de bout en bout sur : VS Code, vraies API de tickets, hôte Rust distant, Telegram réel (faux serveur seulement).
- Disque presque plein : un build ou un banc peut échouer pour cette seule raison.

## 5. État de la garde (sur `main` + formatage, 2026-12-09)

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | rouge au départ (3 fichiers), vert après `style: cargo fmt` |
| `cargo clippy --workspace --all-targets -- -D warnings` | vert |
| `cargo test --workspace --no-fail-fast -- --test-threads=4` | 3099 passés, 0 échec |
| `pnpm -C web/app check` | vert (JS 43,20 Ko brotli sur 60, CSS 12,20 Ko sur 14) |
| `git diff --exit-code web/app/src/gen` | vert |
| `tmrw api openapi \| diff - sdk/openapi.json` | identique |
| `tmrw docs reference --no-daemon` | écrit, aucun changement |
| `e2e:all`, `e2e:problems`, `e2e:spinners` | ok, ok, ok |
| `bench/perf.sh check` | OK : aucune cible manquée, aucune régression |
| `bench/proofs.sh` | écrit : hooks 104/104, skills 24/24, plugins 5/5, console propre ; matrice 414 faites, 1 à faire |
