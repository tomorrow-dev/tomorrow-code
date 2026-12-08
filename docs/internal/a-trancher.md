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
- **P14, jeton de builds lourds (2 au plus)** : question : qu'est-ce qu'un « build lourd » (commandes `cargo build|test|clippy`, `docker build`, configurable par projet ?) et où le compter (par daemon, entre sessions) ? Recommandation : liste de motifs `delivery.heavyCommands` par projet (défaut `cargo`, `docker build`, `pnpm build`), jeton tenu par `Admission` du daemon, 2 au plus.
- **P14, workflows lancés à la main comme nœuds du graphe** : dépend de la même décision sur le graphe durable (moteur d'autonomie, ligne « Moteur d'autonomie » du backlog) ; recommandation : enregistrer `tmrw workflow --bg` comme nœud `adhoc` sans PR.
- **P1 / Maquettes premium (`glow-up`)** : la validation du design system et des 3 écrans est humaine.
- **Vitesse perçue mesurée, P12, P4 (fin), `/batch` et workflows, backlog piloté, intégrations retenues, B1, matrice à 100 %** : chacun est un lot de plusieurs éléments non spécifiés ou attend une mesure de 3 jours de garde verte ; à découper en éléments du backlog avant de les confier à un agent.
- **Valider les 9 tâches Rust du corpus, #182** : hôte injoignable (`build-host`) et session tierce.
- **Rejouer en conditions réelles (dogfood)** : activité continue d'usage, pas un élément livrable.
