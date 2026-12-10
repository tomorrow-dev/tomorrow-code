# À trancher

Ce qui attend une décision ou une action de l'utilisateur (mise à jour le 2026-12-09, avant son retour du 10/12 à 9 h). Le travail décidé avance sans attendre.

## Actions

- **Essai VS Code de 5 minutes** (`docs/guides/vscode-essai.md`) : dernière ligne « à faire » de la matrice (414 faites, 21 remplacées, 67 hors périmètre, 1 à faire). Elle ferme `3kbx`, `vfu3`, et avec 3 jours de garde verte (compteur dans `guard-log.md`) la bascule B1 (`v4ua`).
- **`sya-dev-01` et `build-host` injoignables** (ssh en délai dépassé) : sans eux, pas de validation des 9 tâches Rust du corpus (`s4yh`) ni d'essai du guide « VPS en 10 minutes » sur machine vierge (`p3fx`).
- **Jetons de test** pour les connecteurs de tickets réels (GitHub Projects v2, Linear, Jira), un par service en variable d'environnement. Le contrat est couvert par `crates/tmrw-work/tests/command.rs`.
- **Capture de l'autonomie (`au5n`, V15)** : à faire à la main sur une instance avec de vrais tickets, une fois V12 et A1 stabilisés.
- **Maquettes premium (`jhk5`, `docs/internal/glow-up/`)** : à valider.
- **Nightly** : relancer les bancs e2e web (overflow, errors, shape, controls, spinners, first-run) quand `/tmp/tmrw-bench.lock` se libère ; ils n'ont pas tourné sur le code final de Réglages et Permissions.

## Décisions ouvertes (recommandation en premier)

- **Descriptions d'outils (Bash, TodoWrite, Task) comme Claude Code :** les ajouter en un seul lot après le noyau « ton », puis refaire les empreintes du banc de cache.
- **`showTurnDuration` :** le livrer seul (type web, `web_bindings`, TUI ensemble) ; utile sur VPS.
- **Notifications de fin de tour et de demande :** les lier à la notification existante.
- **Historique des actions de la personne :** aujourd'hui dans `localStorage` (100 lignes). Recommandation : une table du journal SQLite et `GET/POST /api/v1/actions`.
- **Mise en place, source des tickets :** la question ne propose que « reprendre » ou « garder » un fichier de tâches ; choisir Jira, Linear ou GitHub Issues dans la page (lecture seule via `tickets.source`, `gh issue list`) reste à décider. Les tests exigés et les zones protégées sont lus par les gardes.
- **Dépôt privé GitHub et identité git dans le web :** livrés sur `/mise-en-place` (commandes `git_publish`, `git_identity`), sur demande de la personne seulement.
- **Captures avant/après par élément (P8b) :** le faire après la fusion, sans bloquer l'élément.
- **Audit A1 :** restent A1-008 à 011, 014 à 016, 018, 019, 020 (dans l'ordre, rien à trancher) ; A1-012 à confirmer dans un vrai terminal.

## Problèmes connus

- Le test `daemon::backlog::tests::the_backlog_of_a_project_is_read_from_its_files_and_changed_through_the_store` échoue sur main (« Ship it » contre « ship it »).
- Le titre de la livraison locale d'un élément du banc est `<id>-<slug>: # Task` : à vérifier avec un vrai planificateur.
