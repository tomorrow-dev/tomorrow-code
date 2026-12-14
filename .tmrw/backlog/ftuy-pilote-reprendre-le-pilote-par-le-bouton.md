---
id: ftuy
title: "Pilote · reprendre le pilote par le bouton pause du web ne règle pas le niveau Autopilote"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Suite de 2oak (058f090f7) : SetPilot et la CLI on always règlent level autopilot + merge auto ; autonomy_view::pause(false) ne le fait pas, les fusions retombent sous D4a. Même règle partout. Rechercher aussi qui a effacé level/merge des entrées acceptance-* du tmrw.jsonc entre le 12 et le 13/12.