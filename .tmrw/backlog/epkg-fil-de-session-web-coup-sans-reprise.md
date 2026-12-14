---
id: epkg
title: "Fil de session web coupé sans reprise"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzynnn
---
Une page de session rebâtie (nouvelles perdues sous charge) renumérotait ses deltas depuis 0 : un client revenait sur une autre histoire. Une page lue une fois fermait son flux aussitôt (reconnexion en boucle, bandeau qui clignote). Un flux refusé (404/502) ou un onglet meneur gelé laissait la page figée jusqu'à l'actualisation, message envoyé compris.