---
id: yglq
title: "Captures d'artefact : Chromium encore lancé en --no-sandbox"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
capture/cdp.rs lance Chromium en --no-sandbox ; depuis m6ky la page est servie avec la CSP de /a/<id>, mais une évasion du moteur de rendu n'a plus de bac à sable. Garder le bac à sable quand l'hôte le permet (non root, userns), --no-sandbox seulement en repli.