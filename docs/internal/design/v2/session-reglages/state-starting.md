# Démarrage du moteur (503)

Fichiers : `state-starting.html / state-starting.fr.html`

**À quoi il sert.** Pendant que le moteur démarre, remplacer l'erreur 503 par une attente rassurante.

**Montré par défaut.** Indicateur, « Je réveille le moteur… », « En général moins de 10 secondes », trois étapes cochées au fur et à mesure, « Nouvel essai dans 3 s ».

**Caché.** Les journaux du moteur (bouton « Que se passe-t-il ? » après 30 s).

**Mots (EN / FR).**
- Waking up the engine… / Je réveille le moteur…
- This is taking longer than usual / Ça prend plus de temps que d'habitude
- Restart the engine / Redémarrer le moteur

**Interactions.** Réessaie seul toutes les 3 s. Après 30 s, bouton Redémarrer le moteur. Mouvement supprimé si prefers-reduced-motion.

**Mesuré (contrôles visibles).** Chargement : 0 contrôle ; lenteur : 2.

**États maquettés.** normal ; slow (plus de 30 s).
