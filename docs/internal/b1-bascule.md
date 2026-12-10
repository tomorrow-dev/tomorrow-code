# Bascule B1

Conditions : matrice de parité à 100 % (`docs/internal/parity-totals.sh`, ligne VS Code incluse après l'essai de 5 minutes),
audit A1 sans P0/P1 ouvert, 3 jours de garde verte consécutifs, puis une semaine d'usage exclusif.

## Compteur de garde verte

Démarré le 2026-12-09. La nightly (`release/nightly.sh`) ajoute chaque résultat à `docs/internal/guard-log.md` ;
`release/guard-days.sh` en tire le nombre de jours verts consécutifs (depuis la première garde verte qui suit la dernière
rouge). Il est écrit dans `docs/proofs.md` (section « Green guard »). Quand la matrice de parité n'a plus rien « à faire »
(`parity-totals.sh`), la nightly dépose `b1-ready` (les jours verts) dans le dossier de données ; le daemon pose alors UNE décision
dans l'inbox (`daemon/switch.rs`, une seule langue, FR/EN) : « Prêt à passer à tmrw au quotidien ? ». Réponses : « Oui, voir
comment » (une notice donne `tmrw doctor` puis `tmrw alias`), « Pas maintenant » (revient dans 30 jours), « Ne plus me le
demander ». Recommandée : « Oui » à 3 jours verts, « Pas maintenant » avant. L'état est dans `b1-switch.json` (jamais deux
questions en même temps, plus rien après « Oui » ou « Ne plus me le demander »).

## Publication des SDK (décision du 2026-12-09, faite le jour même en préversion)

Premières préversions publiées le 2026-12-09 : `@tomorrow-dev/sdk` 0.1.0-alpha.1 (npm, tag `next`) et `tmrw-sdk` 0.1.0a1 (PyPI,
import `tmrw_sdk`). L'organisation npm `tomorrow-dev` existe. À la bascule, on publie les versions stables.

1. npm : la publication directe sans 2FA disparaît en janvier 2027. Chemin retenu : un jeton granulaire « Read and write
   (stage only) » limité à la portée `@tomorrow-dev` (7 jours), `npm stage publish --tag next` (npm 12 : `npx npm@latest`)
   depuis `sdk/ts`, puis une personne approuve dans « Staged Packages » avec sa 2FA. Le tag `latest` pointe sur `0.0.0-stage`
   (créé par npm au premier envoi) : le déplacer avec `npm dist-tag add @tomorrow-dev/sdk@<version> latest` (2FA).
2. PyPI : le premier envoi d'un projet exige un jeton « entire account » ; le créer, `twine upload`, puis le supprimer
   aussitôt. Ensuite jeton limité au projet. La licence s'écrit en texte (`license = { text = "FSL-1.1-ALv2" }`), PyPI refuse
   l'identifiant FSL comme expression SPDX.
3. Version : celle de `tmrw` à la bascule, `release/version.sh next`, reportée dans `sdk/ts/package.json` et
   `sdk/python/pyproject.toml` (alpha : `0.1.0-alpha.N` / `0.1.0aN`).
4. Contrôle : `tmrw api openapi | diff - sdk/openapi.json` (identique), `pnpm -C sdk/ts typecheck && pnpm -C sdk/ts build`,
   `python -m pytest sdk/python/tests`, `pnpm -C sdk/ts pack --dry-run`, `python -m build && twine check dist/*`.
5. Les jetons restent hors du dépôt, et sont supprimés après l'envoi.
6. Après : étiquette `sdk-vX.Y.Z`, ligne dans le CHANGELOG, et la version du SDK suit celle de `tmrw` à chaque release stable.
