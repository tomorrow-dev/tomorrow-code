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
