---
id: 5epg
title: "Aperçus 5/9 : bouton Aperçu et panneau intégré (web)"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzf
criteria:
  - {"text": "Parcours Lancer → Ouvrir → Arrêter et panneau aux trois tailles, sans débordement ni erreur console", "proof": "pnpm -C web/app e2e"}
  - {"text": "Captures du bouton, du menu et du panneau", "proof": "pnpm -C web/app shots:check"}
---
Objectif : Bouton à états dans l'en-tête du projet + menu ▾ (Dev/Build prod, Copier le lien, QR, Journal, Arrêter) ; premier lancement « X détecté · cmd · port [Lancer] [Modifier] » ; échec avec action ; panneau iframe (Mobile/Tablette/Bureau, Capture, ↗), plein écran + barre de retour sur téléphone, éclair « mis à jour » au HMR. Spec web § 6.5.

ADR 0026, spec web § 6.5. Après la release v0.1.16. Un commit.

Dépend de : 6x6u.

Gelé jusqu'à la 0.2.0 (stabilisation).
