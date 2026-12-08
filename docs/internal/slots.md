# Répartition des slots (2026-12-08)

Deux harnais travaillent en même temps sur ce dépôt. Chacun n'écrit que dans ses slots :

| Slots `~/.cache/tmrw-work/` | Qui |
| --- | --- |
| `slot-3`, `slot-4` | Claude Code (session de l'utilisateur) |
| `slot-1`, `slot-2`, `slot-5`, `slot-6` | session tmrw lancée dans ce dépôt |

- Ne jamais committer un fichier modifié qu'on n'a pas écrit soi-même : `git add` fichier par fichier, jamais `-A`.
- Compilations en `nice -n 19 … -j 2`, deux à la fois au plus sur la machine (15 Go de RAM).
- `cargo clean` d'un slot à soi dès que son `target` dépasse 20 Go : le disque s'est rempli deux fois le 2026-12-08.
