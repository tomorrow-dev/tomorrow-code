---
id: giiy
title: "Tests · tmrw-web ne compile plus : push.rs sans le champ previews de Question"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
crates/tmrw-web/src/push.rs:612 construit tmrw_web_types::Question sans previews (ajouté par f2f0913f9) : cargo test -p tmrw-web échoue, et tsrc ws warm retombe sur l'ancien mode à chaque vps-run.