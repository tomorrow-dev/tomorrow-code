# Session

Fichiers : `session.html / session.fr.html`

**À quoi il sert.** Suivre et piloter ce que fait l'agent sur une tâche : lire le fil, comprendre les changements, répondre, donner la suite.

**Montré par défaut.** Titre de la session, état en une ligne (« En cours · 4 min · totolist · 68 % restants »), le fil avec les pas-à-pas résumés en une ligne chacun (« A lu 6 fichiers », « A modifié 3 fichiers », « A lancé les tests — 24 réussis »), une carte de diff lisible avec une phrase d'explication, la seule question en attente épinglée au-dessus de la saisie (Oui / Pas maintenant), la saisie.

**Caché.** Le détail de chaque pas-à-pas (liste des fichiers, commandes), le diff complet des autres fichiers, la pièce jointe (mobile : dans le menu), le profil de permissions (mobile : dans le menu), le détail du quota (page Usage).

**Mots (EN / FR).**
- Back / Retour
- Working · 4 min / En cours · 4 min
- Read 6 files / A lu 6 fichiers
- Changed 3 files / A modifié 3 fichiers
- Show the full diff / Voir tout le diff
- Tell me what to do next… / Dis-moi quoi faire ensuite…
- Balanced / Équilibré
- Reconnect / Reconnecter

**Interactions.** Toucher un pas-à-pas le déplie. Oui / Pas maintenant répondent à la question épinglée. Le chip du profil ouvre la page Permissions. Entrée envoie, Maj+Entrée saute une ligne. La saisie reste à portée de pouce sur mobile ; le fil démarre en bas.

**Mesuré (contrôles visibles).** Bureau (hors rail) : retour, plus, Oui, Pas maintenant, pièce jointe, saisie, envoyer, profil = 8. Mobile (sans onglets, plein écran) : retour, plus, Oui, Pas maintenant, saisie avec son bouton envoyer = 5.

**États maquettés.** normal ; empty (3 suggestions de départ) ; loading (squelette) ; error (connexion perdue, bouton Reconnecter) ; long (titre et chemin très longs, coupés proprement) ; quota (bandeau « il te reste 9 % »).
