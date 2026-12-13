---
id: 3wdk
title: "Livraison : une preuve « outil absent » compte comme réussie dans Executor::satisfied"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Executor::satisfied (autonomy.rs, règle de guard partagée avec merge depuis pjmu) clôt une étape qui n'a rien écrit si run_proofs ne trouve pas d'échec ; or Proof::Unrunnable (review.rs) compte comme réussie : une étape vide dont l'outil de preuve manque passe « satisfaite par main ». Même défaut que cx46, sur l'autre chemin. Relevé par le lot pilote 2, 2026-12-13.