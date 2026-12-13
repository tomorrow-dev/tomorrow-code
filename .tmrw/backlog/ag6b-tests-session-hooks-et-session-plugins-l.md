---
id: ag6b
title: "Tests : session::hooks et session::plugins lisent le vrai dossier personnel"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Sur le VPS (utilisateur sam), cargo test -p tmrw --lib échoue sur session::hooks::tests::a_trusted_folder_runs_every_hook... (headless.listens(PreToolUse) faux, hooks.rs:1178) et session::plugins::tests::at_the_terminal_a_project_settings_file_enables_no_plugin (plugins/tests.rs:548 : un second message sur le plugin tomorrow-skills du ~/.claude de la machine). Les tests dépendent des réglages et de la confiance du compte qui les lance.