# Plan : autonomie fiable et entièrement visible depuis le web (zéro SSH)

Établi le 2026-12-12 après la démo d'autonomie sur `brained` (VPS de sam, tmrw 0.1.15). Item de tête :
`jqe3` (urgent). Critère de fin unique : **une démo d'autonomie complète, de la création des tickets à leur
fusion, sans aucun accès SSH**, prouvée par le banc d'autonomie (lot F) en nightly.

## 0. Ce que la démo a montré (21 problèmes)

| # | Problème | Lot |
|---|---|---|
| 1 | Redémarrer le daemon coupe les sessions et les agents | E1 |
| 2 | Release partie sans garde complète (fmt rouge, clippy et tests non lancés) | G1 |
| 3 | Fins normales comptées comme plantages ; blocage au 3ᵉ (`autonomy.rs` `give_back`, `ATTEMPTS`) | A1 |
| 4 | Ticket orphelin `doing` sans agent qui occupe l'unique place | A2 |
| 5 | Règle « un ticket à la fois avant la première livraison » jamais expliquée | B3 |
| 6 | Pas de relance automatique après échec | A3 |
| 7 | Niveau d'autonomie : projets de test en autopilot, brained non ; défaut à fixer | A5 |
| 8 | Questions de cadrage invisibles dans le web | B1 |
| 9 | Demande de fusion invisible, titrée « # Task », résolue seulement via `inbox/<id>` | B1, B4 |
| 10 | Statut faux : « À faire » pendant l'exécution, « In progress » en attente de fusion | B2 |
| 11 | Carte figée : « Blocked: … » périmé, critères « 0 of 2 » pendant que les étapes passent | B2 |
| 12 | `tmrw pilot status` muet : « on, day and night » | B3 |
| 13 | Pas de suivi de l'étape en cours ni des sous-sessions du workflow | B5 |
| 14 | Session bloquée après « verdict ok » (relecture parallèle, à prouver) | C1 |
| 15 | Session lancée depuis `~` : sauvegarde de tout le dossier (≈50 Go) avant de travailler | C2 |
| 16 | Workflow `builtin:item` impose `sonnet` malgré le modèle par défaut | A4 |
| 17 | Changement de modèle refusé pendant un tour | C3 |
| 18 | `worktree.tomorrowSource` inconnu de `tmrw config` | D3 |
| 19 | Commit « chore(backlog): update <id> » sur `main` à chaque changement d'état | A6 |
| 20 | Les modèles citent les ids au lieu des titres de tickets | B4 |
| 21 | `release.sh` lent, non relançable, build distant en 404 | G2 |
| + | Décision de fusion restée `pending` au journal après la fusion ; message de fusion « # Task » | B1, B4 |

## 1. Principes

1. **Tout état d'attente a une forme dans le web** : texte en clair, recommandation, bouton qui débloque. Un
   test de contrat fait échouer la CI locale si une nouvelle sorte d'attente n'a pas sa forme web.
2. **Le pilote se répare seul** ; il ne bloque que sur une vraie décision humaine.
3. **Le web est la seule interface d'exploitation** : tout ce qui a été fait par SSH pendant la démo a un
   équivalent web ou CLI documenté (et la CLI n'est jamais nécessaire).
4. **Rigueur inchangée** : aucune garantie retirée pour aller plus vite (relecture, vérification, fusion).
5. **Prouvé, pas supposé** : chaque lot a un test ; le banc d'autonomie rejoue la démo.

## 2. Lots

### A. Pilote qui enchaîne seul (bloquant)

- **A1. Échecs comptés juste.** `crates/tmrw/src/daemon/autonomy.rs` (`follow`, `give_back`, crashes de
  `JobState`) et `review.rs` (side file des tentatives). Ne compte comme échec que : processus mort sans
  rapport, erreur fatale, preuve rouge sans aucun progrès. Ne comptent pas : arrêt sur question, arrêt
  après un critère livré (règle « un critère par session »), SIGTERM de service, session `stop` par la
  personne. Le compteur repart à zéro à chaque commit de progrès ou critère prouvé.
  Tests : un plan qui pose des questions, une session qui livre un critère et s'arrête, un redémarrage :
  aucun ne bloque ; trois vrais plantages consécutifs sans progrès bloquent.
- **A2. Ticket orphelin repris.** Au démarrage du daemon et à chaque battement : un élément `doing` sans
  nœud vivant ni session connectée est repris (relance du nœud) ou rendu à `ready` ; il ne compte plus dans
  la limite en cours. Test : daemon tué pendant un nœud → au redémarrage, reprise sans intervention.
- **A3. Relance avec délai croissant** au lieu du blocage pour les échecs transitoires (1, 5, 15 min) ; le
  blocage n'arrive qu'après le seuil A1, avec la raison et un bouton « Relancer » (lot B).
- **A4. Modèle respecté partout.** Le workflow `builtin:item` et ses étapes (exécution, checks, relecture,
  supervision) prennent le modèle du projet/de l'utilisateur (`model`, `CLAUDE_CODE_SUBAGENT_MODEL`) ; plus
  de `"model":"sonnet"` codé. Test : réglage `opus` → toutes les sessions d'un item en Opus.
- **A5. Niveau par défaut.** Un projet sans réglage n'est jamais en autopilot (décision utilisateur) ; le
  passage en autopilot se fait depuis le web (Réglages du projet) en un geste, avec ce qu'il implique.
- **A6. Plus de commit de backlog sur `main` à chaque état.** Les changements d'état du pilote ne sont plus
  committés un par un : regroupés dans le commit de livraison de l'item, ou gardés hors de `main`
  (fichier d'état ignoré). À trancher (Q1).
- **A7. Questions en autopilot.** Une question réversible prend sa recommandation sans arrêter le nœud
  (déjà vrai sur la démo après passage en autopilot) ; une irréversible passe « À toi » sans compter comme
  échec. Les fusions qui ajoutent une dépendance : réglage `merge.dependencies: ask|auto` (défaut `ask`).

### B. Tout visible et actionnable dans le web (bloquant)

- **B1. Une file « À toi » unique et exhaustive.** Questions de cadrage (gates du graphe,
  `planning.rs:90`), demandes de fusion (`review.rs` `HOLD_DEPENDENCY`), tickets bloqués, quotas, plan B :
  tous dans la ligne « À toi » (spec 5 § 2) et sur la carte du ticket, avec recommandation et réponse en un
  clic. `resolve_decision` accepte l'id que le web affiche (plus de préfixe `inbox/` caché). Une décision
  résolue est `settled` au journal. **Test de contrat** : toute variante d'attente du daemon a une
  projection web ; un test liste les `NodeState::Waiting*` et les `InboxKind` et échoue si l'une manque.
- **B2. Carte du ticket vraie en temps réel.** Statut « En cours » pendant tout le workflow ; « À toi »
  quand il attend ; critères prouvés au fil des étapes ; plus de ligne « Blocked: … » laissée dans la
  description (la raison vit dans un champ, pas dans le corps). Étape courante : « Étape 2/2 : lancer en une
  commande · vérifications (Verify) · 1 min ».
- **B3. « Pourquoi ça n'avance pas »** sur le projet et le ticket : une phrase et un bouton — attend ta
  décision · un seul ticket jusqu'à la première livraison (avec « en lancer un autre quand même ») · limite
  en cours atteinte · relance dans 5 min · quota. Même texte dans `tmrw pilot status`.
- **B4. Titres partout.** Messages de fusion, décisions, notifications et réponses des modèles citent le
  titre du ticket et de l'étape, jamais `# Task` ni l'id seul (prompt, skill `tmrw`, outils `Ticket` et
  `backlog`, `NodeCard`).
- **B5. Activité du workflow dans le web.** Les sous-sessions d'un item (exécution, checks, relecture,
  supervision) apparaissent sous le ticket : ce que fait l'agent, outils, durée, modèle, coût ; ouverture
  de chaque sous-session. Spec 5 § 7.
- **B6. Tickets C3, C4, C5** (spec 5) livrés dans ce lot : question unique multi-surfaces, Tableau à 4
  colonnes et ligne « À toi », gestes de décision, temps réel.

- **B7. Progression continue, sans jamais recharger.** Demande de l'utilisateur (2026-12-12) : on sait
  précisément où on en est, partout, en temps réel.
  - Chaque ticket porte un indicateur de progression : étape n/N du plan, critères prouvés x/y, étape et
    action courantes (« vérifications · Verify · 42 s »), temps écoulé, coût, prochaine étape attendue.
  - Projet et jalon : barre d'avancement (tickets livrés, en cours, en attente), estimation de fin.
  - Tout est poussé par le daemon dès que l'état change (graphe, nœuds, journal, fichiers du backlog,
    décisions, sous-sessions du workflow) ; aucun écran ne demande de recharger. Constat de la démo : la
    carte d'« Initialiser le projet » n'a changé qu'après un rechargement.
  - Une perte de connexion se rattrape sans trou ; un indicateur discret dit si l'affichage est en direct.
  - Test e2e : un changement d'état côté daemon (nouveau nœud, critère prouvé, décision, fusion, statut)
    apparaît dans la page ouverte en moins d'une seconde, sans rechargement ; même chose pour le Tableau,
    la carte, l'Accueil et la ligne « À toi ».

### C. Sessions fiables

- **C1. Blocage après « verdict ok ».** Reproduire par un test (relecture parallèle annulée puis relancée,
  vérification anticipée) ; la fin de tour n'attend jamais une tâche annulée ; borne de sécurité qui
  journalise au lieu de bloquer.
- **C2. Points de reprise** (`23aa`) : image avant des seuls fichiers touchés, jamais de sauvegarde du
  dossier entier, jamais bloquant ; avertissement au lancement depuis `~` (`bubg`).
- **C3. Changement de modèle/effort pendant un tour** accepté, effectif au tour suivant, pastille « au
  prochain tour ».

### D. tomorrow-source

- **D1. Bac à sable dans l'espace** (`gwu7`), test bout en bout avec un vrai sous-agent.
- **D2. Workflow du pilote dans les espaces** : `builtin:item` et les tâches parallèles passent par
  `tmrw-workspace` ; build chaud partagé (`4b75`).
- **D3. `worktree.tomorrowSource` dans le schéma** de `tmrw config` ; activé par défaut quand D1 et D2 sont
  verts et la machine le permet.

### E. Exploitation sans couper

- **E1. Mise à jour sans couper** (`ecfe`) : `tmrw update` / redémarrage du service attend que les
  sessions soient au repos (ou les met en pause et les reprend) ; un SIGTERM de service n'est jamais un
  échec (A1).
- **E2. Mise à jour depuis le web** : bouton « Mettre à jour » dans Réglages, avec la liste des sessions
  actives et le choix d'attendre.

### F. Banc d'autonomie (la preuve)

- **F1.** Un scénario automatique : projet neuf, 3 tickets (dont un qui pose une question et un qui ajoute
  une dépendance), autopilot ; il interagit **uniquement par l'API du web** (lire « À toi », répondre,
  valider la fusion) et vérifie : tout fusionné, aucun blocage à tort, temps et coût.
- **F2.** Il tourne dans la nightly ; rouge, pas de release.

### G. Release et garde

- **G1.** Garde complète verte avant toute release (fmt, clippy, tests, garde web, banc d'autonomie).
- **G2.** `release.sh` (`faee`) : tous les cœurs sur machine libre, cibles en parallèle, relançable après
  interruption (détecte le commit de version déjà poussé), build distant avec accès à la dépendance
  tomorrow-source (ou vendored).

## 3. Ordre et parallélisme (3 slots, disque ≈ 50-70 Go)

| Vague | Slot 1 | Slot 2 | Slot 3 |
|---|---|---|---|
| 1 (bloquant démo) | A1 + A2 + A3 | B1 (file « À toi » + contrat) + B7 (poussée en direct) | A4 + A7 + B4 (titres) |
| 2 | B2 + B3 + B7 (indicateurs) | B5 + B6 (C3) | C1 |
| 3 | E1 + E2 | B6 (C4, C5) | F1 + F2 |
| 4 | A5 + A6 | C2 + C3 | D1 → D2 → D3 |
| 5 | G1 + G2, puis release 0.1.16 et mise à jour du VPS sans couper (E1) | | |

Après la vague 1, une release intermédiaire peut partir si le banc F n'est pas prêt : rejouer la démo
brained à la main **uniquement depuis le web**.

## 4. Décisions (prises le 2026-12-12)

- **Q1.** L'état des tickets du pilote est commité avec le travail fusionné (commit de livraison) ; entre
  deux, il reste local. Plus de « chore(backlog): update » sur `main`.
- **Q2.** En autopilot, une fusion qui ajoute une dépendance demande toujours (« À toi », un clic).
- **Q3.** Relance après échec transitoire à 1, 5 puis 15 min ; blocage après 3 vrais plantages sans aucun
  progrès ; un progrès remet le compteur à zéro.
- **Q4.** Le travail des trois slots arrêtés (suites de la relecture, Tickets C2, bac à sable tsrc) est relu
  et repris dans le plan (lots B6, C, D1).

## 5. État de `brained` au moment du plan

Socle d'« Initialiser le projet » fusionné (`8177001`, message « # Task » à corriger par B4) ; étape 2
(« lancer le projet en une commande, avec test de fumée et README ») en cours ; projet en autopilot, Opus
par défaut (workflow encore en Sonnet, A4), `worktree.tomorrowSource` activé.
