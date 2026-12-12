---
id: 0024
title: "Ressenti d'application native : menus contextuels adaptatifs partout"
status: accepted
spec: 2
paths: ["web/app/**"]
---

## Context

Agir sur un ticket, une session ou une décision demande d'ouvrir un panneau et d'y chercher un bouton. La
personne veut se sentir dans une application native, de bureau ou mobile selon l'appareil.

## Decision

- **Menu contextuel partout** : tickets et cartes (Ouvrir, Changer d'état, Cadrer, Démarrer, Pause, Lier à…,
  Renommer, Dupliquer, Copier le lien, Supprimer ; actions groupées en multi-sélection) ; sessions (Ouvrir,
  Renommer, Reprendre, Arrêter, Bifurquer, Exporter, Supprimer) et messages (Copier, Citer dans la saisie,
  Rembobiner ici, Créer un ticket depuis ce message) ; « À toi » et décisions (Accepter la recommandation,
  Répondre autrement, Plus tard, Voir le ticket, Voir le diff) ; projets (Ouvrir, Autopilot on/off,
  Réglages, Archiver), fichiers et code (Copier le chemin, Ouvrir dans l'éditeur, Citer dans la session),
  PR (Ouvrir, Fusionner, Voir le diff).
- **Adaptatif** : seules les actions possibles maintenant, selon l'objet, son état et le rôle de la personne ;
  l'action principale en premier ; raccourci affiché à droite ; sections ; actions destructrices en bas, en
  rouge. Un même objet a le même menu partout.
- **Natif par plateforme** : bureau = clic droit, touche Menu / Maj+F10, bouton « … » au survol, navigation au
  clavier ; mobile = appui long avec retour haptique, feuille du bas à grandes cibles, balayage d'une ligne
  pour les deux actions les plus fréquentes. Le menu du navigateur reste sur les champs texte et les liens.
- **Ressenti natif, partout** : chaque action du menu a son raccourci et figure dans Cmd-K, même vocabulaire ;
  glisser-déposer (cartes, fichiers vers une session, tickets vers un jalon, sessions vers un projet) ;
  annuler universel (Ctrl/Cmd+Z et une barre « Annuler » après chaque action, au lieu de confirmations) ;
  mises à jour optimistes, transitions courtes, squelettes de chargement, jamais d'écran figé.

## Consequences

Un registre unique des actions par type d'objet alimente le menu, la palette Cmd-K, les raccourcis et les
gestes mobiles ; un test e2e vérifie qu'un clic droit et un appui long ouvrent le bon menu sur chaque objet.
