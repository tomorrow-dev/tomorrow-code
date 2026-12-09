# À trancher

Ce qui attend une décision ou une action de l'utilisateur. Le travail décidé avance sans attendre.

## Blocages d'environnement (2026-12-08)

- **Disque plein** : `/` à 100 % (2,4 Go libres). `~/.cache/tmrw-work/slot-3/target` pèse 15 Go. Tout build Rust local
  risque de remplir le disque ; rien n'a été supprimé sans accord. Proposition : `cargo clean` dans slot-3 (sous les 20 Go
  de la règle, donc à valider), ou agrandir le volume.
- **`sya-dev-01` injoignable** (ssh en délai dépassé) : les builds lourds Rust n'ont pas d'hôte. Le lot P4 (moteur de
  backlog, Rust) et la suite P7 à P9 qui en dépendent attendent un hôte ou de la place disque.


## État du pilotage (2026-12-08, 18 h)

- Livré : P1 (jetons d'état, badge, progression, squelette, ligne, banc de captures, banc « DOM au repos »), P4a (fichiers
  `.tmrw/backlog` et `.tmrw/roadmap`, rang fractionnaire, `tmrw backlog check`).
- Arrêté faute de disque (1,4 Go libres) : P4b (index et statut d'exécution dans le daemon) demande de recompiler la crate
  `tmrw` (~1 Go de plus par `cargo check`). P5 (Kanban, Roadmap), P2 (accueil), P3, P6 à P9, P11 à P13 en dépendent ;
  P10 (navigation) n'a pas de sens avant la page Roadmap.
- Pour reprendre : libérer de la place (`cargo clean` ou `rm -rf target/debug/incremental` dans slot-3, 7,9 Go de cache
  régénérable) ou rendre `sya-dev-01` joignable. Rien n'a été supprimé.


## Dogfooding P17 : bascule du backlog de tomorrow-code (2026-12-08)

- **Question :** quand `.tmrw/backlog` devient-il la seule source, et que devient `docs/backlog.md` ? Tant que d'autres
  agents cochent `docs/backlog.md` en parallèle, deux copies divergent.
- **Fait :** `tmrw backlog import` a rempli `.tmrw/backlog` et `.tmrw/roadmap` d'après `docs/backlog.md` (section et
  parent gardés dans le corps de chaque élément) ; `docs/backlog.md` est conservé tel quel (texte libre, notes
  « Livré / Reste », historique) et n'est pas lu comme source quand `.tmrw/backlog` existe.
- **Recommandation :** après la clôture des lots en cours, supprimer `docs/backlog.md` des cochages (le Kanban devient
  l'outil), le garder en lecture seule comme archive, et refaire un import à vide si un écart apparaît (`rm -r
  .tmrw/backlog .tmrw/roadmap` puis `tmrw backlog import`).


## Publication des SDK (2026-12-08)

- **Question :** publier `@tmrw/sdk` (npm) et `tmrw_sdk` (PyPI) à la bascule B1, ou les garder livrés par le dépôt ?
  Aujourd'hui version 0.0.0, `private`.
- **Recommandation :** publier à la bascule, version alignée sur celle de `tmrw`, nom npm sous l'org `tomorrow-dev`
  (compte et jeton à fournir par Sycatle). Rien ne bloque côté code.

## Bascule B1 : état de la matrice (2026-12-08)

- `parity-totals.sh` : 396 faites, 21 remplacées, 67 hors périmètre, 19 à faire (18 dans « TUI → web », 1 dans
  « Intégrations » : extension VS Code, T7). B1 attend la clôture de ces 19 lignes, la garde verte 3 jours et l'audit A1.

## Contrôle après fusion et prévisualisation (P8, 2026-12-08)

- **Question :** que vérifie « annulation automatique si `main` casse » quand le projet ne déclare aucune commande ?
  Livré : les commandes `tomorrow.proofs` du plugin du projet tournent sur `main` après la fusion ; sans commande, rien
  n'est vérifié. Recommandation : un réglage `delivery.check` par projet (commande unique, défaut vide), et pour une
  prévisualisation déployée une URL `delivery.preview` appelée (HTTP 2xx) après la fusion.
- **Question :** captures avant/après par élément : lancées par le skill `run` (P8b), sur la prévisualisation locale
  avec les données de démo. Recommandation : le faire en P8b, après la fusion, sans bloquer l'élément.
## P9 : « Annuler » une décision prise pour toi (2026-12-08)

- **Question :** que défait « Annuler » quand la recommandation a déjà été appliquée par la session ?
- **Fait :** la décision est remise en attente dans la boîte (sans recommandation ni échéance) et n'apparaît plus dans
  « Décidé pour toi ». L'effet déjà produit n'est pas défait.
- **Recommandation :** pour les décisions réversibles, enregistrer l'inverse de l'action à côté de la décision et
  l'exécuter à l'annulation ; sinon laisser tel quel.
- **Estimation du temps gagné :** max(30 min, 6 × délai machine) par élément livré, à confirmer ou remplacer.

## Critique de complétude du backlog (2026-12-09)

Cochés avec preuve : connecteurs de tickets, parité web (restes ligne par ligne dans `parity.md`), A1-002, `tmrw update` qui relance le daemon ; les 6 éléments `.tmrw/backlog` déjà cochés dans l'archive sont passés `done`. Restent ouverts, sans travail possible seul :

- **Connecteurs de tickets, vraies API (GitHub Projects v2, Linear, Jira)** : essai impossible sans jetons ni projets de test. Action : fournir un jeton par service (variables d'environnement) ; la suite `crates/tmrw-work/tests/command.rs` couvre le contrat.
- **P14, jeton de builds lourds (2 au plus), fait le 2026-12-09 selon la recommandation (verrous de fichiers partagés plutôt que `Admission` du daemon : ils valent entre processus de session sans le daemon)** : question : qu'est-ce qu'un « build lourd » (commandes `cargo build|test|clippy`, `docker build`, configurable par projet ?) et où le compter (par daemon, entre sessions) ? Recommandation : liste de motifs `delivery.heavyCommands` par projet (défaut `cargo`, `docker build`, `pnpm build`), jeton tenu par `Admission` du daemon, 2 au plus.
- **P14, workflows lancés à la main comme nœuds du graphe, fait le 2026-12-09 (nœud `adhoc` sans PR)** : dépend de la même décision sur le graphe durable (moteur d'autonomie, ligne « Moteur d'autonomie » du backlog) ; recommandation : enregistrer `tmrw workflow --bg` comme nœud `adhoc` sans PR.
- **P1 / Maquettes premium (`glow-up`)** : la validation du design system et des 3 écrans est humaine.
- **Vitesse perçue mesurée, P12, P4 (fin), `/batch` et workflows, backlog piloté, intégrations retenues, B1, matrice à 100 %** : chacun est un lot de plusieurs éléments non spécifiés ou attend une mesure de 3 jours de garde verte ; à découper en éléments du backlog avant de les confier à un agent.
- **Valider les 9 tâches Rust du corpus, #182** : hôte injoignable (`build-host`) et session tierce.
- **Rejouer en conditions réelles (dogfood)** : activité continue d'usage ; premier rejeu fait le 2026-12-09 par `bench/autonomy-dogfood.sh` (sans réseau, à relancer à chaque friction), restes `d0g1` et `d0g2`. Un élément du pilote en mode « Je valide » arrête tout le pilote (la demande de fusion est irréversible) : voulu par le texte du pilote, à confirmer.
## A2 : audit A1-008 et suivants, reste et cadrage (2026-12-09)

- **Corrigé (attendu sans ambiguïté) :** A1-021 pour les états de session du daemon (« waiting for a message », « starting »,
  « not responding », « stopped » passent par `daemon.session_*`, traduits), A1-037 (`(s)` résolu d'après le nombre dans
  `t()` et `say()`), A1-039 (espace avant la note des types de notification). `?p=` par nom court (`shell/scope.ts`) :
  l'URL est réécrite avec l'id du projet une fois le registre lu. `tmrw update` redémarre le service installé quand une
  version est posée. `Project.slots` : déjà livré (`e6eeea52`).
- **Reste, attendu écrit dans l'audit, rien à trancher (à faire dans l'ordre) :** A1-008 (une ligne par sous-agent,
  description propre), A1-009 (file en bulles grisées pendant le stream), A1-010 (ne pas afficher l'état poussé vide),
  A1-011 (bilan d'interruption), A1-014 (nom du projet au lieu du chemin), A1-015 (titre tiré de la demande),
  A1-016 (squelette de chargement, pas d'état vide), A1-018 (panneau Session fermé à 1280 px), A1-019 (graphe du cache),
  A1-020 (390 px). Livrés le 2026-12-09 : A1-022 (`mission_view` avant la connexion du worker n'est plus un refus ;
  un `.mcp.json` illisible ne coupe plus tout `/api/v1` ; l'arbre de Code n'interroge pas sans projet), A1-024
  (`daemon status`, `doctor` et `daemon run` disent que le web n'a pas démarré), A1-027, A1-032, A1-033, A1-034
  (`daemon stop` arrête un daemon au premier plan), A1-035, A1-038 (Contexte masqué à 0k), A1-040 (plus de choix
  Réorienter/En file quand rien ne tourne). Le texte « (objective: ) » de A1-038 n'a pas été retrouvé dans le code.
- **A1-017 et A1-020 refaits sur le web réel (2026-12-09) :** le bandeau « Hors ligne » venait de `connected`, faux tant que
  la source d'événements n'était pas ouverte (et à la coupure d'un onglet caché) ; il ne s'affiche plus qu'après une erreur
  du flux. Le retard de la page Session : `/api/system` (appelé par chaque page pour l'offre du service) sondait le socket du
  daemon lui-même sur un thread du runtime et attendait 2 s, bloquant les autres requêtes, dont le snapshot. Aussi corrigés :
  422 à l'ouverture d'une session finie (menu, titre, historique) et 401 de la page d'appairage. Garde : `pnpm -C web/app e2e:real`.
- **Question A1-023 :** proposer d'installer le service pour tout daemon lancé à la main, ou seulement quand l'origine est
  `transient` ? Recommandation : tout daemon sans service (« Service: not installed »), une fois par appareil, refusable.
- **Question A1-025 / A1-026 :** le web écoute 8 à 10 s après le démarrage et l'API est lente à froid. Recommandation :
  ouvrir le port d'abord (réponse 503 « démarrage » avec reprise automatique côté PWA), puis charger le reste ; mesurer
  avec `bench/perf.sh` avant de viser un chiffre.
- **Question A1-012, A1-028 à A1-031, A1-036 :** TUI et suggestions de la Vue : A1-028 et A1-031 sont de simples textes ;
  pour A1-036 recommandation : ne montrer aucune suggestion tant que l'instance est vide plutôt que des exemples fictifs.
  A1-012 à confirmer dans un vrai terminal avant de corriger.
  Fait : A1-028 (le texte n'existe plus depuis `ca8bb923`), A1-031 (la ligne n'est plus écrite), A1-036 (aucune suggestion
  fictive dans le code : rien à retirer).

## D4a : fusion seule après 10 livraisons sans « Renvoyer » (2026-12-09)

- **État :** le profil `guardProfile` `fast` (défaut du daemon) fusionne déjà seul au vert hors bornes
  (`autonomy.rs`, `review::merge_hold`) ; D4a (cadrage `phases-3-6.md`) veut l'inverse par défaut : livraison à l'inbox
  tant que la confiance n'est pas gagnée. Les deux ne tiennent pas ensemble.
- **Question :** garde-t-on `fast` par défaut (aucune proposition à faire) ou passe-t-on à « Fusionner / Renvoyer »
  par défaut, avec la proposition au dixième ?
- **Recommandation :** suivre D4a. Défaut `safe` côté fusion (ask_merge) pour un projet neuf ; le compte des
  livraisons fusionnées d'affilée est tenu par projet dans le journal (remis à 0 par un « Renvoyer » ou une annulation
  de livraison) ; au dixième, une entrée d'inbox « Fusionner seul dans <projet> ? » (Accepter / Pas maintenant) ;
  accepter écrit le réglage du projet (`autonomy.merge: auto`), refuser repousse la proposition de 10 livraisons.
  Rien n'est construit tant que le défaut n'est pas tranché : un changement de défaut modifie le comportement de tous
  les projets existants.

## B1 : matrice à 100 %, dernière ligne (2026-12-09)

`parity-totals.sh` : 414 faites, 21 remplacées, 67 hors périmètre, 1 à faire (Intégrations, extension VS Code : preuve d'usage
dans un VS Code réel). Les six lignes « TUI → web » sont faites ; GitHub Actions, `tmrw github`/`pr`, OTel, dictée et agent teams
sont vérifiés (tests ajoutés pour `tmrw github` et la dictée).

- **Question :** passer la ligne VS Code à `fait` sur la seule foi du `claudeProcessWrapper` (testé sans éditeur), ou attendre
  l'essai d'une personne dans VS Code ?
- **Recommandation :** attendre l'essai (5 minutes : ouvrir l'extension Claude Code avec `claudeProcessWrapper` sur tmrw, un prompt),
  puis passer la ligne à `fait` et proposer la bascule B1 dans l'inbox.

## Revue des éléments `.tmrw/backlog` non terminés (2026-12-09)

Douze éléments étaient hors `done` ; `d0g1` et `d0g2` sont corrigés (preuve : `bench/autonomy-dogfood.sh` vert, trois contrôles de plus sur le snapshot ; la nightly le lance, sans bloquer). Passés `done` avec preuve : `n2ia` (#182 : les six lignes « worktree » de `parity.md` sont `fait`, service `tmrw-worktree`, tests verts) et `xwol` (les six correctifs sont sur `main` : `3169eba4`, `de4c5fb6`, `c9aa8caa`, `7b48491b`, `80ca2a88`, `d4e39fb4` ; `cargo fmt --check` et `clippy --workspace --all-targets -D warnings` verts, tests ciblés verts ; la suite complète reste celle de la nightly, rouge au 2026-12-08 sur le formatage de `tmrw-work`, corrigé depuis). Restent ouverts, chacun pour une raison que seul un humain, un hôte ou le temps lève :

- **`3kbx` (matrice à 100 %) et `vfu3` (intégrations retenues)** : `parity-totals.sh` donne une seule ligne à faire, l'extension VS Code (preuve d'usage dans un VS Code réel, voir « B1 : matrice à 100 % »). Toutes les autres intégrations de `vfu3` sont `fait`. Action : l'essai de 5 minutes, puis passer la ligne à `fait`.
- **`v4ua` (B1)** : trois jours de garde verte (la nightly était rouge les 2026-12-08, aucun vert depuis le 2026-12-07), A1 sans P0/P1 et une semaine d'usage exclusif : durée, pas du code. Dépend aussi de la décision sur la ligne VS Code.
- **`au5n` (V15, GIF de l'autonomie)** : demande une capture d'écran de l'interface réelle avec de vrais tickets ; ni écran ni compte de démo ici. `bench/autonomy-dogfood.sh` donne la trame du scénario (quatre items, décision, PR) ; la capture se fait à la main une fois V12 et A1 stabilisés.
- **`jhk5` (maquettes premium, `glow-up`)** : la validation du design system et des trois écrans est une décision de goût, avant toute production.
- **`p3fx` (V5, doc publique)** : tout est livré sauf l'essai du guide « VPS en 10 minutes » sur une machine vierge ; `sya-dev-01` et `build-host` sont injoignables (ssh en délai dépassé le 2026-12-09), aucune machine vierge sous la main.
- **`s4yh` (valider les 9 tâches Rust du corpus)** : `bench/validate.sh --all` veut `build-host`, injoignable le 2026-12-09 ; une validation locale écraserait la règle des builds lourds sur l'hôte dédié.
- **`rpuz` (P12)** : le parallélisme calculé, l'enchaînement, la préparation, le nettoyage disque et le cache (décision : pas de cache commun, mesure dans `docs/backlog.md`) sont livrés. Les trois lots restants sont livrés : tests ciblés (Cargo par paquet, Node par script `test`, sans preuve de plugin), reprise sans perte (sessions adoptées ou relancées, worktrees préparés gardés), mise à jour sans attendre les tours (les sessions sont adoptées par le nouveau daemon). Ferme.
- **`xut7` (P8)** : fusion seule sur preuves, annulation automatique si `main` casse (`cdbe8ba1`), « Annuler » en un geste, lien de PR et captures par élément sont livrés. Reste la décision de la section « Contrôle après fusion et prévisualisation » (réglages `delivery.check` et `delivery.preview`) : sans elle, un projet sans commande `tomorrow.proofs` n'a pas de contrôle après fusion.
- **`tagn` (A2)** : les restes sont ceux de la section « A2 : audit A1-008 et suivants » (A1-009, 010, 020 à faire dans l'ordre ; A1-017, 023, 025, 026, 012 en attente de décision ou de la passe sur le web réel avec un build qui embarque le front).
