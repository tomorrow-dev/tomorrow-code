# TUI · Pied de page

Fichiers : `tui-footer.html / tui-footer.fr.html`

**À quoi il sert.** Une seule ligne toujours visible qui dit où on en est.

**Montré par défaut.** Pastille d'état + état en mots (« en cours 4 min », « attend ta réponse », « hors ligne »), profil de permissions, quota restant, et à droite les deux touches utiles (Ctrl+A agents, ? aide). À 60 colonnes, seul « ? aide » reste.

**Caché.** Modèle, jetons, coût : dans /status.

**Mots (EN / FR).**
- working / waiting for you / offline / en cours / attend ta réponse / hors ligne
- 68% left / 68 % restants
- ? help / ? aide

**Interactions.** Aucune interaction directe : la ligne reflète l'état. Le quota passe en ambre sous 20 %.

**Mesuré (contrôles visibles).** 0 contrôle (indicateurs), 2 raccourcis affichés à 100 colonnes, 1 à 60.

**États maquettés.** 100 et 60 colonnes ; 4 états du pied de page.
