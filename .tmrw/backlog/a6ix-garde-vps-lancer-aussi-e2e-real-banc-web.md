---
id: a6ix
title: "Garde VPS : lancer aussi e2e:real (banc web contre le vrai daemon)"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
Le banc réel (62964fcf4) n'est lancé que par release/nightly.sh, coupé sur la machine locale ; la garde du VPS doit le lancer (Chromium fourni par tmrw capture) et le rendre bloquant après quelques passages verts. 2026-12-13.