# Autonomie dans le terminal (`/autonomy`)

Pages : `tui.html` (EN), `tui.fr.html` (FR). États : tout va bien, bloqué, en pause, vide, erreur ; largeurs 100 et 60 colonnes (boutons « 100 col. / 60 col. »). Captures : `captures/tui-<état>-<100|60>-1440.png`, `-390.png`.

**À quoi il sert.** Le même écran que le web, en texte, ouvert par `/autonomy` : la même phrase d'état, les mêmes causes, les mêmes mots et chiffres.

**Montré par défaut.** En-tête (`/autonomy`, projet, niveau appliqué, `[p] Pause` ou `[p] Reprendre`) ; la phrase d'état ; « Pourquoi ça ne bouge pas ? » avec une touche par correction (`[a] Autoriser`, `[r] Répondre`, `[d] Créer un dépôt`, `[c] Changer de compte`, `[g] Régler`, `[f] Corriger`) ; les éléments avec leurs six étapes en glyphes (● fait, ◐ en cours, ○ à venir, ! bloqué, ? à toi) et le coût ; les réglages avec leur source (✓ appliqué, ! contredit) ; l'historique avec `[u] Annuler`. Ligne de touches en bas.

**Caché.** Le détail technique (`d`) : journal du moteur et graphe de tâches, comme sur le web. Un élément s'ouvre avec Entrée (sa session et ses travaux liés).

**À 60 colonnes.** Chaque élément passe sur deux lignes (titre et coût, puis étapes, assistant, durée), chaque réglage sur deux (valeur, puis source), chaque bouton de diagnostic sur sa ligne. Rien n'est coupé, aucun mot n'est tronqué. Sous 60 colonnes, l'écran défile verticalement, jamais en largeur.

**Interactions.** `↑↓` entre éléments, `Entrée` ouvre, `l` niveau (mêmes trois cartes en texte), `p` pause/reprise, `d` détail, `Échap` ferme. Toutes les actions de diagnostic ont une touche et sont annulables quand c'est possible.

**États.** Bloqué : bandeau d'ancien réglage puis les cinq causes. Vide : « Aucun élément. Écris ce que tu veux, ou /import. ». Erreur : « Je n'ai pas pu joindre le moteur », `[r] Réessayer`, pause indisponible.
