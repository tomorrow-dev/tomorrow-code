---
id: n291
title: "Artefacts 1/7 : panneau à onglets dans la session"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzja
criteria:
  - {"text": "Les onglets Session, Diff, Fichiers, Fiche ticket et Aperçu s'ouvrent, se réordonnent et passent en plein écran", "proof": "pnpm -C web/app e2e"}
  - {"text": "Sur téléphone, un onglet s'ouvre en plein écran et ← retour revient à la conversation", "proof": "pnpm -C web/app e2e:overflow"}
---
Objectif : Le panneau de la session devient un panneau à onglets (Session, Diff, Fichiers, Fiche ticket, Aperçu) : plusieurs onglets, réorganisables par glisser, ↗ plein écran ; sur téléphone, plein écran avec barre de retour.

ADR 0027, spec web § 5.6 et § 6.6. Après la release v0.1.16, après les Aperçus (ADR 0026). Un commit.

Dépend de : zk6b.

Gelé jusqu'à la 0.2.0 (stabilisation).
