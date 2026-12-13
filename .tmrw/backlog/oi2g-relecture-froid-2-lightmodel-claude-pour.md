---
id: oi2g
title: "Relecture à froid 2 · lightModel Claude pour un exécuteur OpenAI/Gemini"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
tmrw-core/src/autonomy/roles.rs ~11/~101 (85b06b42c) : lightModel vaut un modèle Claude même si l'exécuteur est OpenAI/Gemini → plans cassés, disjoncteur. Garde other_claude_model (cf. tmrw-core/src/delivery.rs). Bloquant.