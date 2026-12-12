---
id: 0023
title: "Autopilot du projet et mode de la session : deux notions, deux noms"
status: accepted
spec: 5
paths: ["crates/tmrw-config/**", "crates/tmrw/src/daemon/**", "crates/tmrw/src/session/**", "crates/tmrw-tui/**", "web/app/**"]
---

## Context

« Autonomie », « pilote », les niveaux `validate_all` / `validate_deliveries` / `autopilot` et le mode `auto`
d'une conversation se confondent. Démo brained du 2026-12-12 : un projet resté en `validate_deliveries`
attendait des réponses invisibles.

## Decision

- **Mode de la session** : ce que l'agent fait sans demander dans une conversation. Noms de Claude Code :
  Demander · Accepter les modifications · Auto · Plan, dans la pastille de la session. Les mots Careful,
  Balanced et Hands-off disparaissent ; « Auto » ne désigne rien d'autre.
- **Autopilot du projet** (remplace « Autonomie » et « pilote » dans l'interface) : interrupteur On/Off par
  projet, éteint par défaut. Allumé, un réglage : « Je valide chaque livraison » ou « Livraison
  automatique » ; une décision irréversible ou une dépendance ajoutée demande toujours. Remplace les niveaux
  `validate_all` / `validate_deliveries` / `autopilot` (lus encore à la migration).
- **Tickets** : toujours disponibles ; on les crée librement dans le Tableau (Travail, toujours visible dans
  la navigation). Autopilot éteint, ils attendent ; « Démarrer » sur un ticket ouvre une session dédiée
  (cadrage puis exécution) qu'on suit comme une conversation.
- **Ce que sait l'agent** : deux lignes stables, fixées au début de la session (cache intact) —
  `Session mode: <mode>` et `Autopilot: off|on (<validation>)`. En session directe, il propose en une ligne
  de créer des tickets quand le travail dépasse la session ; il n'en crée pas sans accord.
- **Création de projet** : directe (formulaire unique, backlog `zwc2`) ; l'Autopilot s'allume ensuite,
  depuis le projet ou une session (« Passer en Autopilot »).

- **Cycle de vie de l'Autopilot** (cadré le 2026-12-12) :
  - Budget par projet et par jour, en $ ou en % du quota, visible en direct ; à 80 % une ligne « À toi »
    prévient, à 100 % l'Autopilot se met en pause et le dit, sans rien perdre.
  - Il travaille jour et nuit ; bouton Pause sur le projet et plage horaire optionnelle.
  - Plus rien à faire (jalon fini, backlog vide) : il livre un bilan (livré, prouvé, coût, ce qui reste à
    toi, lien « Essayer ») et passe en veille ; il ne crée jamais de tickets de lui-même.
  - Notifications web et mobile groupées par vague, jamais une par événement ; réponse depuis la
    notification.

- **Allumer l'Autopilot** (cadré le 2026-12-12) :
  - Depuis une session, « Passer en Autopilot » : l'agent résume ce qui reste à faire en un jalon et des
    tickets posés dans Idées/À cadrer, montrés en liste ; on retire ou renomme, puis « Lancer l'Autopilot ».
    Rien ne part sans ce clic. Le travail non terminé de la session est commité sur une branche et devient
    le ticket « Finir : … », repris en premier.
  - La session reste ouverte comme poste de pilotage : état des tickets, ajout de tickets, pause, réponses
    aux questions « À toi » ; elle ne modifie plus le code pour ne pas entrer en conflit avec les agents.
  - Sans session : interrupteur en tête de Travail (On/Off, validation, budget du jour, ce qui partira en
    premier), commande `/autopilot` dans toute session du projet, et « Lancer ce jalon en Autopilot ».
- **Démarrer un ticket, Autopilot éteint** : une conversation normale, la fiche épinglée en tête (objectif,
  fini quand, critères x/y), mêmes étapes que l'Autopilot ; on intervient à tout moment en écrivant ; la
  livraison s'inscrit sur le ticket.
- **Plusieurs projets en Autopilot** : chacun son budget du jour ; quand le quota du compte se tend, le
  projet marqué prioritaire passe d'abord ; les sessions de la personne passent toujours avant l'Autopilot.
- **Bilan de fin de jalon** : livré et prouvé (critères, preuves, captures avant/après si visuel), ce qui est
  « À toi » (tests humains, décisions en attente, hypothèses prises), coût et temps (total, par ticket,
  écart à l'estimation). Pas de lien « Essayer » dans ce lot.

- **Tickets créés à la main** (cadré le 2026-12-12) : un titre suffit (« Plus » déplie description,
  critères, priorité, jalon, parent, dépendances ; capture ou lien collés). Autopilot éteint, rien n'est
  cadré seul : bouton « Cadrer » (lecture seule, remplit la fiche) puis « Démarrer ». Les critères écrits par
  la personne ne sont jamais supprimés : le cadrage ajoute leur commande de preuve, signale un critère
  invérifiable avec une reformulation, et peut en suggérer d'autres marqués « proposé ». Les tickets que
  l'agent propose en session directe arrivent dans Idées après l'accord de la personne, avec un lien vers
  la session.
- **Source de vérité des tickets : un propriétaire par information** (décision du 2026-12-12, remplace
  « tmrw source de vérité + import ») :
  - Sans outil externe : `.tmrw/backlog` fait foi (versionné, lisible par tout harnais).
  - Avec GitHub Issues, board, Linear ou Jira branché : l'outil fait foi sur le « quoi » (existence, titre,
    description, assigné, étiquettes, ouvert/fermé) ; tmrw fait foi sur le « comment » (fiche de cadrage,
    critères et preuves, décisions, étapes, coût), dans `.tmrw/`. Retour vers l'outil : un commentaire
    résumé tenu à jour sur l'issue (état, critères x/y, question en attente, lien tmrw) et la fermeture à
    la livraison. On répond aux questions dans tmrw (ou depuis la notification).
  - Migration explicite, par projet : « Importer et faire de tmrw la référence » ; jamais par défaut.
- **Pull requests** : si le projet travaille en PR, l'Autopilot en ouvre une par ticket, décrite depuis la
  fiche (critères, preuves) ; la PR est un moyen de livraison, le ticket tmrw reste la référence. Les PR
  ouvertes par d'autres sont importées comme tickets à relire. Sans PR (push direct), fusion locale sous
  verrou.
- **Équipe** : chaque ticket a un responsable (créateur ou assigné) qui reçoit ses questions ; à défaut, le
  responsable du projet ; les assignés importés deviennent responsables. Allumer l'Autopilot et changer son budget sont réservés aux responsables du projet.

- **Productivité de l'Autopilot** (décidé le 2026-12-12, après la démo brained) :
  - Une session par étape, qui traite tous ses critères, prouve et committe ; elle ne repart à neuf qu'en
    cas de contexte saturé ou de vrai échec (fin de la règle « un critère par session »).
  - Après le premier livrable, tous les tickets prêts sans dépendance ouverte partent en parallèle, jusqu'à
    N agents (3 par défaut, réglable selon le quota et la machine), chacun dans son espace.
  - Tout le jalon est cadré d'avance, en un lot en lecture seule à l'allumage ; ses questions arrivent en
    une seule vague « À toi », puis l'exécution enchaîne sans pause.
  - Les dépendances annoncées et validées au cadrage sont fusionnées sans redemander ; seule une dépendance
    imprévue demande encore.

- **Productivité, suite** (décidé le 2026-12-12) :
  - Environnement préparé une fois et partagé : à l'allumage et à chaque changement du lockfile, tmrw
    installe les outils déclarés (mise, pnpm…) et les dépendances une seule fois ; agents et preuves
    l'utilisent (couche chaude Tomorrow Source si active, cache partagé sinon). Un outil manquant est dit
    une fois, au début.
  - Preuves en continu : à chaque modification, en arrière-plan, seulement ce que le diff touche ; preuve
    complète une seule fois avant la fusion ; la carte montre les critères passer au vert en direct.
  - Pas de temps mort : un agent libre démarre le ticket suivant pendant la relecture ou la fusion du
    précédent ; un conflit de fusion est réglé par l'agent du ticket, dans sa session.
  - Contexte d'office à chaque agent : fiche du ticket et décisions du projet, carte du dépôt tenue à jour à
    chaque fusion (stable pour le cache), skills gardés du projet, résumé des tickets voisins (en cours et
    fraîchement fusionnés).
  - Nuit et week-end sur un budget dédié, distinct du budget du jour ; il ralentit si les sessions de la
    personne ont besoin du quota ; bilan au matin.
  - Mesure : tickets livrés par heure, en une ligne discrète en tête de Travail (et dans le statut de
    l'Autopilot), détail au clic.

- **Sécurité de l'Autopilot sans friction** (décidé le 2026-12-12) :
  - Pas de juge LLM des commandes en Autopilot ; il reste possible en session interactive.
  - Bac à sable allégé par défaut : ouverts d'office le projet et son worktree, les caches d'outils (pnpm,
    npm, cargo, mise) et les registres de paquets (npm, crates.io, PyPI…) ; pas de quarantaine bloquante
    sur les paquets validés au cadrage. Toujours fermés : le reste du dossier personnel (clés, tokens,
    autres projets) et le réseau hors registres, sauf demande.
  - Les espaces Tomorrow Source assureront l'isolation quand ils seront actifs.
  - Réglage explicite « bac à sable off » par projet, pour un projet de confiance sur une machine dédiée ;
    jamais par défaut.

- **Organisation d'un agent autonome** (décidé le 2026-12-12) :
  - Liste de tâches seulement quand l'étape compte au moins 3 actions distinctes (fin de l'obligation
    systématique « Keep a task list » du workflow) ; la carte du ticket l'affiche en direct (x/y).
  - Sous-agents autorisés pour : lecture et recherche en parallèle (lecture seule, résumé rendu) ; morceaux
    indépendants d'une étape (chacun dans son espace, l'agent principal assemble) ; avis à froid sur une
    erreur qui résiste ; écriture ou lancement des tests pendant que l'agent code.
  - Bornes : au plus 3 sous-agents à la fois par agent, décomptés du budget du ticket, visibles sous le
    ticket ; pas de sous-agent de sous-agent.

- **Aucun budget par défaut** (décidé le 2026-12-12, prime sur les mentions de budget ci-dessus et dans la
  spec 5) : ni en tokens ni en euros, ni par projet, ni par jour, ni par nuit, ni par ticket, ni pour les
  sous-agents. Le coût est mesuré et affiché ; une limite ne s'applique que si la personne en règle une
  (par projet, jour, nuit ou ticket). Sans réglage : pas de pause, pas d'alerte de dépassement.

- **Lots de tickets voisins** (décidé le 2026-12-12) : par défaut un agent par ticket. Le pilote confie à un
  même agent un lot de 3 tickets au plus quand ils sont estimés petits, que leur cadrage annonce les mêmes
  fichiers ou modules, et qu'aucun n'a de question en attente ni de dépendance non livrée. Livraison ticket
  par ticket : un commit et ses preuves chacun, fusion et passage à « Fini » dès qu'il est prêt (une PR par
  ticket si le projet travaille en PR) ; un échec ne bloque que son ticket. Chaque carte dit « Traité avec
  … » ; la vue Graphe relie les tickets du lot ; on sort un ticket du lot en un clic.

## Consequences

Renommage dans le TUI, le web, la CLI (`tmrw pilot` garde son nom en alias de `tmrw autopilot`), la config
et les textes du prompt. Les projets existants en `autopilot` gardent l'Autopilot allumé en livraison
automatique ; les autres l'ont éteint.
