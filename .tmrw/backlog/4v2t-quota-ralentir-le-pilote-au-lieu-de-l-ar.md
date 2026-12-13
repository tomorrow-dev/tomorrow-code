---
id: 4v2t
title: "Quota : ralentir le pilote au lieu de l'arrêter quand une fenêtre risque de s'épuiser"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
VPS 2026-12-13 : sam-token à 76 % de sa fenêtre 7 jours, reset dans 3 j ; le pilote s'arrête net (« paused until the quota resets », autonomy.rs ~347 pace.runs_out → Stop::Quota). Décision de l'utilisateur : réduire le nombre d'agents pour finir pile à la remise à zéro (pacing), arrêt seulement vers 95 %.