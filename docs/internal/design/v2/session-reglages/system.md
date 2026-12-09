# Système

Fichiers : `system.html / system.fr.html`

**À quoi il sert.** Dire si tout va bien, et sinon quoi, en une phrase, avec le bouton qui répare.

**Montré par défaut.** Un grand état (« Tout va bien », vérifié il y a 5 secondes). En cas de problème : la phrase (« Je n'arrive pas à joindre Claude : ta connexion a expiré. ») et un seul bouton (Se reconnecter). Plusieurs problèmes : une carte par problème, chacune avec sa phrase et son bouton.

**Caché.** Le détail des cinq contrôles (moteur, accès à Claude, ordinateurs, disque, service) sous « Voir le détail ». Le pastille du rail reprend l'état (« Tout va bien », « 1 problème »).

**Mots (EN / FR).**
- Everything is running well / Tout va bien
- Sign in again / Se reconnecter
- Free up space / Libérer de la place
- Restart the engine / Redémarrer le moteur

**Interactions.** Le bouton lance la réparation et la carte passe en « Je vérifie… » puis revient à « Tout va bien ». Aucune action destructive sans confirmation.

**Mesuré (contrôles visibles).** Bureau et mobile : 0 contrôle quand tout va bien (+ Voir le détail) ; 1 par problème sinon.

**États maquettés.** normal ; problem (connexion expirée) ; several (disque presque plein + ordinateur hors ligne) ; loading ; error (moteur muet, bouton Redémarrer).
