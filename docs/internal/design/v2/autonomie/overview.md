# Autonomie (`/autonomie`)

Pages : `overview.html` (EN), `overview.fr.html` (FR). États : tout va bien, bloqué, question, en pause, contradiction, vide, erreur, texte long (+ détail technique ouvert avec `?open=1`). Captures : `captures/overview*-1440.png`, `-390.png`.

**À quoi il sert.** Comprendre en cinq secondes si le moteur travaille, ou pourquoi il ne travaille pas, sans rien bidouiller. Remplace les pages Goals, Tickets et les notices du pilote éparpillées (voir `README.md`).

**Montré par défaut, dans cet ordre.**
1. Une phrase d'état et sa pastille de forme (« Je travaille : 3 assistants au travail, 3 éléments en attente. Prochain : … » / « En pause : une question t'attend. » / « Rien n'avance : je ne peux pas écrire dans ton projet. »), avec le gros bouton **Mettre en pause / Reprendre** à droite (barre collée en bas sur mobile).
2. Un bandeau d'avertissement quand deux réglages se contredisent (« Un ancien réglage « Prudent » l'emporte sur ton niveau « Autonome » », bouton Corriger).
3. « Pourquoi ça ne bouge pas ? » : une ligne calme (« Rien ne bloque ») ou un diagnostic en phrases, chacun avec le bouton qui corrige (Autoriser, Répondre, Créer un dépôt, Changer de compte, Régler), classés « Bloquent le travail » puis « Ralentissent ou font attendre ». Le cas du VPS (permission refusée en travail d'arrière-plan, qui ne peut pas demander) est le premier : « L'assistant ne peut pas écrire : permission refusée. Autoriser ».
4. Le pipeline : six tuiles (À faire, Questions, En préparation, Vérification, À valider, Livré) avec leur nombre, puis une ligne par élément : où il en est (6 segments + libellé), depuis quand, quel assistant, quel coût. Un clic ouvre l'élément (`item.md`) : son travail et celui de ses travaux liés.
5. « Réglages en vigueur » : chaque réglage avec sa SOURCE (« Appliqué, vient de ce projet », « Vient du niveau », « Vient du niveau appliqué »). Une contradiction colore la ligne et dit ce qui est appliqué et ce qui a été choisi.
6. « Historique » : dernières livraisons et décisions prises pour toi, chacune annulable avec son délai.
7. « Voir le détail technique », replié : journal du moteur (le message brut, comme « Permission denied: Write needs approval, headless mode cannot ask ») et graphe de tâches.

**Caché.** Le détail technique (replié) ; le choix du niveau (feuille `level.md`, ouverte par Changer) ; les anciens réglages (visibles seulement quand ils gênent).

**Mots.** Autonomie / Autonomy · Je travaille / Working · En pause / Paused · Pourquoi ça ne bouge pas ? / Why isn't it moving? · Questions (étape, pas « cadrage », voir glossaire) · À valider / To approve · Réglages en vigueur / Settings in force · Décisions prises pour toi / Decisions I made for you · Corriger / Fix · Autoriser / Allow. Niveaux : Prudent / Équilibré / Autonome (pas « pilote automatique », voir glossaire).

**Interactions.** Pause bascule vers l'état « En pause » dans la maquette (puis Reprendre revient). Une ligne du pipeline ouvre l'élément. Chaque bouton de diagnostic corrige la cause et la ligne disparaît. Annuler : un geste, délai affiché. Clavier bureau : `J/K` entre éléments, `P` pause/reprise, `W` pourquoi.

**États.** Vide : une phrase, le pipeline à zéro, deux amorces (Décrire ce que je veux, Importer ma liste), réglages toujours visibles. Erreur : bandeau « Je n'ai pas pu joindre le moteur. Ton travail est en sécurité. », dernier état connu atténué, Réessayer à la place de Pause. Texte long : titres et notes passent à la ligne, rien n'est coupé.

**Mesuré (contrôles visibles, état tout va bien).** Bureau 8 : Travail, Recherche, Compte, Pause, liste d'éléments (les 6 tuiles font corps avec elle), Changer, historique (une liste), détail technique. Mobile 5 : Pause, éléments, Changer, historique, détail. État bloqué : un bouton de plus par cause, chacun disparaît quand la cause est réglée.
