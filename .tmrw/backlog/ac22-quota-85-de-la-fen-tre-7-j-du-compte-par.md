---
id: ac22
title: "Quota · à 85 % de la fenêtre 7 j du compte par défaut, plus aucune étape ne démarre nulle part jusqu'au reset"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
VPS 2026-12-13 19:04 UTC : sam-token à 7d 85 % (resets in 2d), quota::pick rend Err (SOON = 0.85) et start_ready ne lance rien : jhzk, vcmn, 47hw ont des nœuds prêts sans dépendance (2392, 2420, 2423) mais aucun ne part, les 4 projets sont à 0 agent pour ~2 jours. Ce n'est pas un doing orphelin. Décider si l'autopilote garde les 15 % restants (seuil, ou part de la fenêtre 7 j réservée à la personne) et le dire dans le statut du pilote au lieu de « keeps 1 place ».