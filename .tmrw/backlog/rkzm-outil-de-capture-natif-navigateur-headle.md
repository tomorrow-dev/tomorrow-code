---
id: rkzm
title: "Outil de capture natif : navigateur headless (URL, taille, thème, page entière)"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
field.decision: "Moteur : Chromium headless piloté en CDP (chromiumoxide ou chromium --headless=new --screenshot --window-size), recommandé : rendu Blink fidèle au navigateur réel, émulation prefers-color-scheme, page entière, tourne sur Linux sans GUI. Obscura (github.com/h4ckf0r0day/obscura, Rust sur V8, Apache-2.0, fait des captures) écarté pour la preuve visuelle : moteur léger pensé pour le scraping d'agents, fidélité CSS/mise en page non garantie face à Blink, or la relecture juge justement le rendu. Playwright : bon mais impose Node et ses navigateurs téléchargés. À réévaluer si Obscura publie une conformité de rendu."
---
Suite de qgnx (c). Un outil de tmrw capture une URL à une largeur (1440, 360) et un thème (clair, sombre), page entière, pour l'agent et pour le moteur, y compris sur un VPS sans navigateur humain. Ordre de choix détecté automatiquement : cet outil natif, sinon un MCP navigateur configuré (Playwright, chrome-devtools…), sinon captures impossibles → « À toi ». Réutiliser .tmrw/proofs/<id>/ (desktop.png, mobile.png, dark.png).