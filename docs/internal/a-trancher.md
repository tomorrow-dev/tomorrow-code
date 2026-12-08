# À trancher

Ce qui attend une décision ou une action de l'utilisateur. Le travail décidé avance sans attendre.

## Blocages d'environnement (2026-12-08)

- **Disque plein** : `/` à 100 % (2,4 Go libres). `~/.cache/tmrw-work/slot-3/target` pèse 15 Go. Tout build Rust local
  risque de remplir le disque ; rien n'a été supprimé sans accord. Proposition : `cargo clean` dans slot-3 (sous les 20 Go
  de la règle, donc à valider), ou agrandir le volume.
- **`sya-dev-01` injoignable** (ssh en délai dépassé) : les builds lourds Rust n'ont pas d'hôte. Le lot P4 (moteur de
  backlog, Rust) et la suite P7 à P9 qui en dépendent attendent un hôte ou de la place disque.

## Constats à confirmer

- Les captures de référence (`pnpm e2e:shots`) montrent un toast « Refused by the daemon (HTTP 404) » sur l'accueil
  avec le faux daemon : un endpoint manque au faux daemon, ou le client en appelle un qui n'existe plus.
