---
id: 0027
title: "Panneau à onglets de session, artefacts et maquettes"
status: accepted
spec: 2
paths: ["crates/tmrw-tools/src/artifact.rs", "crates/tmrw-store/src/", "web/app/src/"]
---

## Context

L'outil Artifact existe (`crates/tmrw-tools/src/artifact.rs`) : l'agent publie une page HTML, chaque version va
dans la table `artifact_versions`, la page est servie à `/a/<id>` et listée par la page web Artefacts. Mais
l'artefact vit hors de la session qui l'a produit : pour le voir, on quitte la conversation. L'aperçu de l'app
(ADR 0026), le diff, les fichiers et la fiche ticket demandent chacun leur propre écran ou tiroir.

Côté qualité, l'item qgnx (qualité visuelle des tickets d'interface) impose une consigne de design, des captures
et une relecture visuelle ; il n'y a pas encore de référence visuelle à laquelle comparer une livraison, ni de
moyen pour la personne de montrer du doigt une zone d'un rendu.

## Decision

- **Panneau à onglets dans la session.** À droite de la conversation, un panneau réunit des onglets : Artefact
  (un par artefact de la session), Aperçu de l'app (ADR 0026), Diff, Fichiers, Fiche ticket. Un onglet s'ouvre
  seul quand l'agent publie un artefact ou lance un aperçu ; plusieurs onglets à la fois, réorganisables par
  glisser, chacun avec ↗ plein écran. Sur téléphone, un onglet s'ouvre en plein écran sous une barre de retour.
  Le panneau actuel (todos, équipe, contexte) devient un onglet parmi d'autres.
- **Artefacts de session.** Un artefact garde le lien vers la session et, s'il y en a un, vers le ticket qui l'a
  produit ; la page Artefacts reste l'index de tous.
- **Maquettage, quatre usages :**
  1. *Directions au choix.* Avant un ticket d'interface, l'agent ou le pilote publie 2 ou 3 maquettes en
     artefacts ; la personne en choisit une ou demande un mélange depuis la fiche ; le choix devient la
     référence du ticket.
  2. *Maquette = critère de preuve.* La maquette validée est jointe au ticket. À la livraison, une capture de
     l'app s'affiche côte à côte avec la maquette et la relecture visuelle (qgnx) juge l'écart.
  3. *Annotations.* La personne clique une zone d'un artefact ou d'un aperçu et écrit une remarque ; elle part à
     l'agent avec la position, le sélecteur quand il existe et une capture de la zone.
  4. *Design system vivant.* Un artefact par projet (jetons, typographie, composants) ; les tickets de direction
     artistique le mettent à jour ; les tickets d'interface suivants le reçoivent comme référence.
- **Producteurs.** L'agent de session, encouragé par son prompt à publier maquettes, rapports et schémas en
  artefacts ; le pilote, qui publie les directions au cadrage et un rapport visuel de livraison (captures,
  preuves, avant/après) en artefact lié au ticket.

## Consequences

- La session devient le lieu où l'on voit tout ce que l'agent produit ; le panneau unique remplace les tiroirs
  dispersés (spec web § 5.6, § 6.6).
- qgnx gagne une référence objective : la maquette validée, puis le design system du projet.
- Les artefacts portent session et ticket : la table `artifact_versions` (ou une table voisine) gagne ces liens.
- Les annotations ajoutent un message structuré (position, capture) au protocole web → daemon.
- Partager un artefact hors du tailnet relève de l'ADR 0028.
- Livré après v0.1.16 et après les Aperçus (ADR 0026).
