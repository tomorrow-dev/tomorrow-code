---
id: 5qt5
title: "Rejouer en conditions réelles : chaque friction rencontrée devient un ticket « dogfood », corrigé le jour même."
status: done
milestone: usage-quotidien-premium
rank: zzzn
---
Première relecture faite le 2026-12-09 : `bench/autonomy-dogfood.sh` (dépôt jetable, démon isolé, modèle scripté `bench/autonomy-mock.py`, sans réseau) rejoue de bout en bout la prise de quatre items : ordre, branche `<id>-<slug>`, todo/doing/done et `test`, fusion après les preuves (un second essai après une preuve rouge), nœuds workflow et adhoc, jeton de builds lourds, résumé du jour, carte web. Frictions corrigées le jour même, un commit et un test chacune : `after: [..]` lu comme vide (refusé), notice d'une session terminée qui arrête le pilote, dossiers de travail des items listés dans la carte du backlog, période « aujourd'hui » à 0. Restes en éléments `dogfood` : d0g1, d0g2. Le script se rejoue à chaque friction nouvelle.
