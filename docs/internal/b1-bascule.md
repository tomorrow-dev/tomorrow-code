# Bascule B1

Conditions : matrice de parité à 100 % (`docs/internal/parity-totals.sh`, ligne VS Code incluse après l'essai de 5 minutes),
audit A1 sans P0/P1 ouvert, 3 jours de garde verte consécutifs, puis une semaine d'usage exclusif.

## Compteur de garde verte

Démarré le 2026-12-09. La nightly (`release/nightly.sh`) ajoute chaque résultat à `docs/internal/guard-log.md` ;
`release/guard-days.sh` en tire le nombre de jours verts consécutifs (depuis la première garde verte qui suit la dernière
rouge). Il est écrit dans `docs/proofs.md` (section « Green guard »). À 3 jours, la nightly dépose `b1-ready` dans le
dossier de données de tmrw ; le daemon pose alors une fois dans l'inbox « Bascule B1 prête, démarre la semaine d'usage
exclusif ? » (recommandation : oui). Le oui démarre `docs/internal/usage-week.md`.

## Publication des SDK à la bascule (décision du 2026-12-09)

Rien n'est publié avant la bascule. Les SDK sont aujourd'hui en 0.0.0 : `sdk/ts/package.json` (`@tmrw/sdk`, `private`) et
`sdk/python/pyproject.toml` (`tmrw-sdk`, paquet `tmrw_sdk`).

1. Comptes et jetons (à fournir par Sycatle) : organisation npm `tomorrow-dev` (nom de paquet `@tomorrow-dev/sdk`, ou
   `@tmrw/sdk` si l'org `tmrw` est obtenue : choisir avant la première publication, le nom ne se change pas), jeton npm
   `automation` ; compte PyPI et jeton limité au projet `tmrw-sdk`. Les jetons restent hors du dépôt
   (`NPM_TOKEN`, `PYPI_TOKEN` dans l'environnement de la machine de release).
2. Version : celle de `tmrw` à la bascule, `release/version.sh next` (X.Y.Z), reportée à la main dans `sdk/ts/package.json`
   (`version`, et retirer `"private": true`, ajouter `"publishConfig": {"access": "public"}`) et `sdk/python/pyproject.toml`
   (`version`).
3. Contrôle : `tmrw api openapi | diff - sdk/openapi.json` (identique), `pnpm -C sdk/ts generate && pnpm -C sdk/ts typecheck`,
   `python -m pytest sdk/python/tests`.
4. Construction à sec : `cd sdk/ts && pnpm pack --dry-run` ; `cd sdk/python && python -m build && python -m twine check dist/*`.
5. Publication : `cd sdk/ts && pnpm publish --access public` ; `cd sdk/python && python -m twine upload dist/*`.
6. Après : étiquette `sdk-vX.Y.Z`, ligne dans le CHANGELOG, et la version du SDK suit celle de `tmrw` à chaque release stable.
