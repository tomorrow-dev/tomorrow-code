# Questionnaire dans le terminal (`/inbox`)

Pages : `questionnaire-tui.html`, `questionnaire-tui.fr.html`. Étapes : 1 Question, 2 Autre choix, 3 Plus tard, 4 Résumé, 5 Fin. Même parcours que le web (`questionnaire.md`), mêmes mots, mêmes chiffres.

**À quoi il sert.** Répondre sans quitter le terminal. Ouvert par `/inbox` ou depuis la ligne de projet de l'écran d'accueil du TUI.

**Montré par défaut.** `/inbox` + projet + barre en blocs `███░░░` et « 3 sur 16 » ; la question ; la réponse recommandée présélectionnée (curseur `›`, puce `●`) ; « Pourquoi » et « Ce qui se passe » ; une seule ligne de touches en bas.

**Caché.** Les autres réponses (touche `o`) ; les choix de report (touche `l`) ; le détail de chaque réponse du résumé (touche `c`).

**Touches.** `Entrée` OK · `o` autre choix · `l` plus tard · `A` tout accepter · `←` retour · `Échap` fermer ; liste : `↑↓` choisir ; résumé : `Entrée` appliquer, `c` changer une réponse, `Échap` annuler sans rien appliquer ; fin : `u` annuler (10 min, ou `/undo`).

**États.** Largeur 40 colonnes OK (retours à la ligne, capture 390 px) ; monochrome possible (le curseur `›` et les puces portent le sens, pas la couleur) ; couleurs : vert = accepté, jaune = choix perso, gris = reporté.

**Mesuré.** Une ligne de touches, au plus 6 actions annoncées par écran.
