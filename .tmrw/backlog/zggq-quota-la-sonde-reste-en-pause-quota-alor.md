---
id: zggq
title: "Quota · la sonde reste en pause quota alors que les autres projets du même compte tournent"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
VPS 2026-12-13 18:20 : probe « stopped: paused until the quota resets » depuis ~14:25, brained/notes-cli/textstat (même compte sam-token) continuent avec 1 place. La pause est par projet et ne se lève pas quand le compte sert de nouveau (040b4fdc4 censé couvrir l'état figé). La sonde est en échec en continu → plus de signal. Une pause quota est par compte : levée pour tous dès qu'un autre projet obtient une réponse.