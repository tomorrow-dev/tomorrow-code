# Stabilisation vers la 0.2.0

## Règle de la phase (décision du 2026-12-13)

- **Gel des features.** Aucune nouvelle capacité jusqu'à la 0.2.0. Les items de features du backlog portent la mention
  « Gelé jusqu'à la 0.2.0 (stabilisation) » et restent derrière les items « Stabilisation : … ».
- **Critère de sortie :** tous les parcours ci-dessous verts en e2e dans la garde (`release/nightly.sh`), puis
  3 jours d'autopilote sans incident ni intervention manuelle sur le VPS de Sam.
- **Machine de l'utilisateur :** 3 agents au plus en même temps, un `target` par slot (pas de `target` partagé entre
  worktrees), jamais `git stash`.
- Un défaut trouvé est corrigé avec son test e2e dans le même commit ; un parcours n'est « vert » que si son test tourne
  dans la garde.

## Plan

1. **Un test e2e par parcours non couvert** (colonne « Couverture » à « aucune » ou partielle) : banc web contre le vrai
   daemon (`e2e/real.ts` étendu) quand le parcours passe par le web, test d'intégration `crates/tmrw/tests/` sinon.
   Chaque test entre dans `e2e:all` ou `cargo test --workspace`, donc dans la nightly.
2. **Chasse aux bugs en usage réel**, parcours par parcours : un agent suit le parcours sur un vrai projet, note chaque
   écart (`tmrw backlog add`), le corrige avec son test.
3. **Autopilote réel sur le VPS** : brained, plus un projet non-web et un projet Rust, en autopilote continu ; chaque
   intervention manuelle est un incident.
4. **Journal d'incidents du daemon avec alerte** : plantage, session morte, boucle, étape en échec répété, intervention
   manuelle ; une alerte part (notification) dès le premier incident, le compteur des 3 jours repart de zéro.

## Parcours

Couverture : fichier de test qui exerce le parcours de bout en bout ; « faux daemon » = banc web sur données simulées,
qui ne prouve pas le parcours réel. Risque : critique (bloque l'autopilote), haut, moyen, bas.

| # | Parcours | Ce que la personne fait | Résultat attendu | Couverture e2e | Défauts connus | Risque |
|---|---|---|---|---|---|---|
| 1 | Installation et premier lancement | `release/install.sh`, puis `tmrw` dans un dossier (ou `~`) | binaire signé installé, daemon lancé, projet proposé, premier token < 5 s | aucune (`crates/tmrw/tests/binary.rs` ne couvre que le binaire) | bubg, 23aa (instantané de `~` : 98fca11c6), zwc2 | haut |
| 2 | Auth et comptes | `tmrw login` (OAuth), clé API, plusieurs comptes | compte actif, quotas lus, bascule sur 429 | `crates/tmrw/tests/accounts.rs`, `crates/tmrw-provider/tests/{auth,accounts}.rs` | hpxu, jxjo | moyen |
| 3 | Session TUI | `tmrw`, conversation, outils, `/` commandes | rendu direct, interruption, fin de tour nette | `crates/tmrw/tests/terminal.rs` | ay4r, om55 | moyen |
| 4 | Session web | ouvrir une session, écrire, suivre le flux, changer de modèle | flux continu, reprise après coupure, défilement stable, bon modèle affiché | `e2e/real.ts` (vrai daemon, modèle scripté, nightly : session ouverte depuis « Nouvelle session », flux morceau par morceau, message après la fin d'un tour, défilement laissé au lecteur et suivi en bas, coupure réseau et reprise sans rechargement, changement de modèle affiché, pris et gardé après rechargement) ; `e2e/smoke.ts`, `e2e/live.ts` (faux daemon) | aac0dbb99 (coupure), b4176cade et nunh (défilement), 634f38d63 et divr (modèle), om55, 0a601f6f6, modèles d'un endpoint absents du choix (80wp), en-têtes de Réglages et Extensions hors écran sur téléphone (80wp) | haut |
| 5 | Headless `-p` | `tmrw -p "…"` en script | sortie texte/JSON conforme Claude Code | `crates/tmrw/tests/headless.rs` | — | bas |
| 6 | Outils | Read/Edit/Write/Bash/Grep/WebFetch/tâches de fond | résultats corrects, jamais d'outil sans fin | `crates/tmrw-tools/tests/*`, `crates/tmrw-core/tests/tool_outputs.rs` | 4z56, ac37, 57f584424 | moyen |
| 7 | Bac à sable | session dans un projet et dans un worktree | écritures limitées aux racines, gitdir commun inscriptible | `crates/tmrw/tests/sandbox.rs` (projet, et worktree d'agent hors du projet : écritures, `git commit` dans le gitdir commun, montages jamais commités) | b8f46cce3, 035a27421, db76, hooks du gitdir commun, tocu | haut |
| 8 | Permissions | règles allow/deny, demandes, mode auto | demande au bon moment, règle mémorisée | `crates/tmrw/tests/cli_flags.rs` ; page `/settings/permissions` (faux daemon) | — | moyen |
| 9 | Hooks | hooks au protocole Claude Code | événements, matchers et réponses identiques | `crates/tmrw/tests/hooks.rs` | — | bas |
| 10 | Plugins et skills | installer un plugin, appeler un skill | skills chargés quel que soit le scope | `crates/tmrw/tests/plugins.rs` (user, project, local, managed, /skill) | ajwa, vxtr, ogcj, ftyf | moyen |
| 11 | MCP | serveurs MCP stdio/http, IDE | outils listés et appelés, reconnexion | `crates/tmrw-mcp/tests/{client,ide,manage}.rs` | — | bas |
| 12 | Sous-agents et workflows | Task, workflow de plusieurs agents | sous-agents bornés, résultat rendu, coût compté | `crates/tmrw-core/tests/subagents.rs` (unitaire), `crates/tmrw/tests/workflows.rs` (e2e) | psl4, 05b1fe868, 7cfb02f84, sessions mortes au démarrage (40704306c) | haut |
| 13 | Mémoire, contexte, compaction | longue session, `/compact`, CLAUDE.md | contexte respecté, compaction sans perte du fil | `crates/tmrw-core/tests/context.rs` | nukj | moyen |
| 14 | Reprise, fork, rewind | `--resume`, fork, `/rewind` | historique intact, fichiers restaurés, jamais bloquant | `crates/tmrw/tests/resume.rs` (vrai binaire, serveur scripté : reprise après SIGKILL pendant un outil, un flux ou un sous-agent ; `rewind_files` dans une session reprise après interruption, fichier modifié remis et fichier créé retiré, historique intact, réponse < 3 s ; `--fork-session` qui garde l'historique sans toucher la session d'origine ni les fichiers) ; `/rewind` du TUI (conversation coupée) non couvert de bout en bout | 23aa, 331e1777e, 98fca11c6 | haut |
| 15 | Requêtes aux fournisseurs | longues sessions Anthropic/OpenAI/Gemini | aucune 400 évitable, fils de messages cohérents | `crates/tmrw-provider/tests/*` (rejeu) | 76uj, hpoi, a2fc9d28b, 35ee0105b, ca1dba245, qgmx | haut |
| 16 | Backlog et tickets | créer, ranger, changer de statut (CLI et Travail) | fichiers `.tmrw/backlog` cohérents, pas de commit sur main, temps réel | `crates/tmrw-work/tests/backlog.rs`, `e2e/live.ts` (faux daemon) | y45v (6a3fa3c3a), 07520d9ee, 5e25e908b, c3a177ec6, fco3, ddau | moyen |
| 17 | Cadrage | cadrer un ticket, répondre aux questions | fiche prête, dépendances justes, question unique | `crates/tmrw/src/daemon/framing_scenarios.rs` (exécuteur réel, planificateur simulé) ; réponse web : `daemon::web::inbox_tests`, `choices.test.ts` | 5oun, quca, 2f59392b8, e28c455a9, e58811eeb, 69f3c476f | haut |
| 18 | Pilote et autopilote de bout en bout | allumer l'autopilote sur un projet | tickets pris, étapes jouées, livrés, sans intervention | `crates/tmrw/tests/autopilot.rs` | ksst, 3buz, hfpp, blv6, 864b27975 (v4ed), 3fb6ff1e3, d6eff05e1, 5214b24c7, 906d44675, f8b2b05f8, 2e9a89cbc, b9be9f60f, 3cf47b4b4 | critique |
| 19 | Fusion et livraison | revue, fusion locale ou PR, conflits | travail validé fusionné, branches nettoyées, rien de vide enregistré | `crates/tmrw/tests/delivery.rs` (fusion locale ; PR GitHub non couverte) ; page `/delivery` (faux daemon) | ihg4 (18c0f4871), z3bv (73bbac3c0), 365991e03, c5c6d75e4, 91882ca84, 7b6401ac9, 1118c6ef7, hdrk, pawp, 5o3l, t2ak | critique |
| 20 | Projets et worktrees | ajouter, renommer, supprimer un projet ; worktrees d'agents | worktrees hors projet, nettoyés, sessions rattachées | `crates/tmrw/tests/projects.rs` (vrai daemon, modèle scripté : ajout, renommage, suppression `--files` daemon en marche ; worktree d'étape dans les données de tmrw, dossier de sa session, parti avec sa branche après livraison, aucun point de montage sur main) ; rattachement web d'une session à son projet : `daemon::backlog` (unitaire) | d97fb76b1, 3fc0c692a (zz63), e6a32fea7, 81187a3b6, zwc2, 7oug, lien `node_modules` partagé, worktrees orphelins, vdu4 | haut |
| 21 | Tomorrow Source (tsrc) | activer un espace tsrc | opt-in, outils dans l'espace | `crates/tmrw-workspace/tests/tsrc.rs` | 7e1532653, 2fql, 5dp4 | moyen |
| 22 | Aperçus existants (captures de preuve) | preuve d'une étape d'interface | capture jointe ou « indisponible » sans échec | aucune | dbf3d894d, qgnx (gelé) | moyen |
| 23 | Journal | page Journal, `tmrw` journal SQLite | historique complet et lisible | `crates/tmrw-store/tests/journal.rs`, `/journal` (faux daemon) | — | bas |
| 24 | Capacité, quotas, coûts | page Capacité, budget de ticket | quotas réels, dépense par ticket juste | `e2e/real.ts` (capacity) | 7cfb02f84, jxjo, 8qjk | moyen |
| 25 | Notifications et décisions | « À toi », cloche, notifications | une notification par fait, file sans décision orpheline | `e2e/smoke.ts` (faux daemon), `e2e/real.ts` (decisions) | a98839e99, 72c40fb13, 6e7617e4d, 93bc3799e | moyen |
| 26 | Mobile et Tailscale | appairer un téléphone (`tmrw web pair`), via Tailscale | appairage, pages lisibles sans débordement | `e2e/overflow.ts` (largeurs), `e2e/real.ts` (téléphone par Tailscale simulé, 390 px) | jqe3 | haut |
| 27 | Daemon : redémarrage et mise à jour | redémarrer le service, mettre à jour le binaire | sessions gardées, pas de faux plantage, pas de rejeu | `crates/tmrw/tests/restart.rs` (service SIGTERM avec binaire remplacé, mise à jour du daemon, SIGTERM qui arrête les sessions) | ecfe, 6muh (2499f408f), 3b382cab4, 5d64f680e, 7ee6d1ace, SIGTERM compté comme plantage, sessions coupées par `tmrw update`, commandes orphelines (pim7), fichiers de nœuds (p4hd), relance workflow (dny6), systemd < 254 (tgwl), faux « not a project » (yezi) | moyen |
| 28 | Release, nightly, installation | `release/release.sh`, nightly | binaires x86_64/aarch64 signés, relançable | `crates/tmrw/tests/release.rs` (+ nightly : garde VPS de kvl4) | faee, 7db89aecf, jlwm, yw6r, hrbh, kvl4, dq7f | moyen |
| 29 | Erreurs du web | daemon en 500/404/coupé | carte d'erreur, jamais de page vide | `e2e/errors.ts`, `e2e/problems.ts` | — | bas |
| 30 | ACP et IDE | tmrw comme exécutant ACP, intégration IDE | protocole respecté | `crates/tmrw/tests/acp.rs`, `crates/tmrw-mcp/tests/ide.rs` | — | bas |
| 31 | Incidents et diagnostic | `tmrw doctor`, incidents vus par l'agent | incident tracé, alerte | aucune | uyif, sk22, vjz2 | haut |
