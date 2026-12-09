# Questionnaire par projet (web)

Pages : `questionnaire.html`, `questionnaire.fr.html`. Étapes (barre de maquette ou `?step=`) : 1 Question, 2 Autre choix, 3 Plus tard, 4 Résumé, 5 Fin. États de l'étape 1 : normal, vide, chargement, erreur, texte long. Équivalent terminal : `questionnaire-tui.md`.

**À quoi il sert.** Vider les 16 questions d'un projet en trois minutes, une à la fois, sans réfléchir à la mise en forme. Feuille de 560 px à droite sur bureau, plein écran sur mobile.

**Étape 1.** Barre « 3 sur 16 » et « 13 restantes, environ 3 min » ; la question ; la réponse recommandée déjà sélectionnée ; « Pourquoi » ; « Ce qui se passe » ; OK en grand, « Autre choix » et « Plus tard » dessous ; « Tout accepter (14) » toujours en haut à droite.

**Caché.** Les autres réponses (étape 2) ; le champ « Écris ta propre réponse » (étape 2) ; les choix de report (étape 3).

**Étape 2.** Liste de réponses avec la suggestion marquée, un champ libre, « OK, prendre celui-ci ». **Étape 3.** Demain matin / Lundi prochain / Seulement si ça bloque ; promesse « Rien ne change d'ici là ». **Étape 4 (« Voici ce que je vais faire »).** Trois groupes : suggestions acceptées (11, repliées après 3), tes propres choix (3, avec « Changer »), redemandé plus tard (2) ; « Appliquer 14 réponses » ou « Annuler, ne rien appliquer » ; rien n'est appliqué avant. **Étape 5.** « C'est réglé. 14 réponses appliquées. », ce qui démarre, « Annuler » pendant 10 minutes avec compte à rebours.

**Mots.** OK · Autre choix / Other choice · Plus tard / Later · Tout accepter / Accept all · Voici ce que je vais faire / Here's what I'll do · Appliquer / Apply · Ma suggestion / My suggestion. Jamais « scoping », « framing ».

**Interactions.** Retour à tout moment (flèche, ou geste). Clavier : `Entrée` OK, `O` autre, `L` plus tard, `A` tout accepter, `←` retour, `Échap` fermer. Une réponse change : la barre avance, jamais de saut de mise en page.

**États.** Chargement : squelettes de la question et des boutons. Erreur : « Tes 2 réponses sont enregistrées » + Réessayer. Vide : « Aucune question pour l'instant ». Texte long : question sur 3 lignes, réponse recommandée et raison étendues, le pied reste visible.

**Mesuré.** Étape 1 : 5 contrôles (fermer, Tout accepter, OK, Autre choix, Plus tard) sur mobile comme sur bureau (le compteur de la maquette ajoute 3 contrôles du fond, sous le voile). Étape 2 : 4 (retour, Tout accepter, liste, OK). Étape 4 : 3 (retour, Appliquer, Annuler) plus les « Changer » par ligne.
