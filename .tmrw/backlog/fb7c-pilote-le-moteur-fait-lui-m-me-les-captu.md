---
id: fb7c
title: "Pilote · le moteur fait lui-même les captures de preuve d'une étape d'interface"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
L'étape ne doit pas penser à capturer : le moteur connaît l'URL du serveur de dev de l'étape et capture desktop/mobile/sombre après l'étape (rattrapage f2f0913f9 étendu). Une capture impossible = étape rouge avec la cause.