---
id: p4hd
title: "Daemon : les fichiers de côté des nœuds (plan-*, cause-*, criteria-*, report-*, failures-*…) s'accumulent sans fin dans les données"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Sur le VPS de Sam (2026-12-13), ~/.local/share/tmrw contient des centaines de fichiers plan-N.json, cause-N.txt, criteria-N.txt, report-N.txt, supervisor-says-N.txt… de nœuds finis depuis longtemps : ils doivent partir avec leur nœud (ou vivre dans le journal).