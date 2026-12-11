# Review de l'interface web (2026-12-11)

Référence unique des défauts de l'UI web : elle absorbe les constats encore ouverts du glow-up et d'A1. Les décisions
qui en sortent sont dans `decisions.md`, sections du 2026-12-11. La cible visuelle, validée par l'utilisateur, est
dans `ui-review/mockups/` (`home`, `work`, `session` et `design-system`, en clair et en sombre à 1440 px).

**Instance et largeurs.** L'instance revue est `tmrw 0.1.13` (code `30439d55`), dans Brave, à 1920, 1440 et 1280 px. Le faux daemon a servi pour les états vide, chargement, charge et premier lancement.

**Captures.** Les 107 captures `a-*` (pilotage, atelier), `b-*` (sessions) et `d-*` (parcours) restent hors dépôt : 20 Mo, dans `~/.cache/tmrw-work/ui-review/docs/internal/ui-review/captures/`.

**Lecture des sévérités.** P0 = pas sérieux (faux, cassé, brut, doublon visible) ; P1 = incohérence ; P2 = finition ; P3 = dette. Une colonne « État » donne soit le commit qui corrige, soit le lot qui le prend.

## 1. Friction face à Claude Code

| Parcours | Claude Code | tmrw web (0.1.13) | Obstacles principaux |
|---|---|---|---|
| Ouvrir un projet et lancer une tâche | `cd p && claude`, on tape : 0 décision | 2 clics, 7 décisions exposées (projet, objectif, autonomie, compte, hôte, `…` de 18 options), focus absent de la saisie | barre « Dis-moi » qui ressemble à la saisie mais crée un élément ; worktree et autonomie par défaut au lieu du dossier courant ; 3 libellés d'autonomie pour un même projet |
| Suivre, répondre, interrompre | le terminal ; Échap ; Entrée met en file | 2 clics ; Entrée = Rediriger ; permission tranchable seulement depuis l'accueil (3 clics, 2 écrans) | Échap interrompt alors qu'un menu est ouvert ; session finie affichée « réfléchit… » |
| Reprendre hier, retrouver, voir le diff | `claude -c`, `--resume` | 18 sessions dont 11 « sans titre », sans date ; le Journal ne cherche que dans les titres ; diff à 2 actions | palette qui trouve 5 fois la même session avec une clé brute |
| Réglages du quotidien | `/model`, Shift+Tab, `/effort`, `claude mcp add`, `/compact` | pastilles dans la session ; pas de modèle par défaut dans Réglages ; aucun ajout de MCP ; 98 contrôles une fois Avancé ouvert | autonomie et mode de permission, deux notions pour une |
| Premier lancement | rien à faire | 3 bulles, puis 3 écrans « Qu'est-ce que tu veux créer ? » | dépôt existant relégué en second ; « 7 choses t'attendent » dès l'arrivée |

**Lenteur.** `/api/backlog` et `/api/autonomy` ont pris de 16 à 60 s pendant la review. Sur une machine reposée et un onglet seul, la même mesure donne 100 à 260 ms.

**Hypothèse sur la cause.** Brave limite à 6 le nombre de connexions HTTP/1.1 par hôte. Chaque onglet visible garde un flux SSE ouvert, donc avec 5 ou 6 onglets les requêtes suivantes attendent leur tour.

**Lot L-perf.** Un seul flux partagé entre les onglets, avec un `BroadcastChannel` et un verrou Web Locks qui élit un leader. Ajouter un squelette dès qu'une requête dépasse 300 ms.

## 2. Notions exposées et fusions

| Notion affichée | Équivalent Claude Code | Proposition |
|---|---|---|
| Dis-moi / Tell me (barre globale) | aucun | retirée des pages ; vit dans Travail (« Nouvel élément ») et la palette |
| Piloter / Steer, Atelier / Workshop | aucun | barre latérale : Accueil, Travail, Sessions ; groupe repliable « Plus » |
| Travail, éléments, jalons, frise, Kanban | aucun | un seul écran Travail : Liste, Tableau (3 colonnes), Frise |
| Objectif / Goal (compositeur) | aucun | replié dans le menu de la saisie |
| Autonomie (3 échelles, 2 vocabulaires) + Permissions | mode de permission (Shift+Tab) | une seule échelle à 3 niveaux, mêmes mots partout ; la puce de session reflète le niveau du projet |
| Compte, Router, compte auto | `/login` | replié ; visible seulement s'il y a plusieurs comptes |
| Hôte, places, slots | aucun | masqué tant qu'il n'y a qu'un hôte ; un seul chiffre cohérent |
| Worktree, Quand (ce soir) | `--worktree` | replié dans le menu de la saisie |
| Décisions, Trancher, « Ce qui t'attend » | invite de permission | « À toi » sur l'accueil, et chaque permission aussi dans la session |
| Rediriger / Mettre en file | file native | Entrée met en file ; Rediriger reste dans le menu |
| Capacité, Système, Artifacts, Journal | `/cost`, `/status` | groupe « Plus » ; Système fusionné dans Réglages |
| Livré, Livraison, « Régler tmrw » | aucun | ligne de semaine sous l'accueil vers Travail |
| Pilote en pause | aucun | état affiché seulement s'il contredit l'attente de l'utilisateur |

## 3. Garder, replier, retirer

- **Garder :**
  - la page session (fil, panneau, Interrompre) ;
  - les commandes slash `/model`, `/effort`, `/compact`, `/clear`, `/diff` ;
  - Shift+Tab ;
  - le premier lancement en 3 étapes, pour un dossier vide.
- **Replier :**
  - les options du compositeur, avec seulement Projet et la saisie visibles ;
  - les 10 écrans d'atelier dans « Plus » ;
  - Réglages › Avancé, en dédoublonnant.
- **Fusionner :**
  - Autonomie et Permissions ;
  - Journal et Sessions, avec une recherche plein texte et des entrées qui ouvrent la session ;
  - Système dans Réglages.
- **Retirer ou renommer :**
  - la barre « Dis-moi » globale ;
  - Entrée qui redirige ;
  - les worktrees `pr-*` listés comme projets ;
  - le panneau Activity, remplacé par le toast et la cloche.

## 4. Règle de hiérarchie de l'information

- **Aujourd'hui, visible au repos.**
  - Ce qui attend une décision (« À toi », recommandation appliquée seule au bout de 15 min).
  - Ce qui tourne (une ligne vivante par agent).
  - Les 5 dernières sessions.
- **La semaine, une ligne.** Livrés, et le jalon proche avec son pourcentage, avec un lien vers Travail.
- **Long terme, sur demande.** Objectifs, frise, journal, capacité : dans Travail ou « Plus », jamais sur l'accueil.
- **Fonctionnement de chaque écran.** Un seul axe, un seul bouton principal ; le secondaire passe au survol, dans un menu ou dans le panneau de droite. Un bloc vide sans action disparaît.

## 5. Prévu et livré

- **Lighthouse (bureau, build de production contre le faux daemon) :** Accueil, Travail, Sessions et Session à 99-100 en
  performance, 100 en accessibilité et 100 en bonnes pratiques. Avant : Session à 97 en accessibilité (titres Markdown
  qui sautent un niveau, pas de `<main>`). Champs sans id ni name : 0 (43 avant), aucun lien dans un `summary`.
- **Décidé mais absent :**
  - une base de captures comparée (`shots.ts` ne compare rien) ;
  - Système › Nouveautés ;
  - Niveau de détail ;
  - Ma semaine ;
  - Montre-moi et Tout annuler ;
  - le coût en heures et en euros ;
  - la page Compatibilité Claude Code ;
  - les astuces de découverte.
- **Partiel :**
  - Design system : jetons `--text-*` et `--dur-*` jamais utilisés, `ui/Line` 0 usage, `ui/Badge` 1, `Progress` 2 face à plus de 8 barres dupliquées.
  - Vues du travail : 5 colonnes au lieu de 3 ; flèches, chemin critique et zoom codés mais non branchés.
  - Retour d'action : 24 `act()` contre plus de 80 `send()` directs.
- **Backlog :**
  - Le `.tmrw/backlog` local, non suivi par git, est une copie périmée : 13 éléments y sont « todo » alors qu'ils sont livrés.
  - Dans le backlog suivi, `sldi` et `xvxe` sont « done » alors qu'ils sont partiels.

## 6. Constats

### Corrigés pendant la review (sur `main`)

| Id | Constat | Commit |
|---|---|---|
| UI-001 | En cours : « Arrêter » passait sous le point, mots coupés (5 enfants pour 4 colonnes) | `e47dd85e` |
| UI-002 | « 340 décisions t'attendent » : notices comptées comme décisions, approbations d'issues sans délai, délai par défaut 30 min | `94af5b2b`, `8a9cf20c` |
| UI-003 | UI en anglais alors que la langue de Claude Code est le français (le daemon ne lisait que la locale) | `54a8113a` |
| UI-004 | Accueil : « Tout est calme » deux fois | `90ca46d6` |
| UI-005 | Échap ferme un menu ET interrompt le tour (2 interruptions involontaires pendant la review, refusées par le daemon) | `c9f2caf8` |
| UI-006 | Palette : clé brute `daemon.session_stopped`, « Échap » en dur dans l'UI anglaise | `c9f2caf8` |
| UI-007 | Toutes les sessions finies affichées « réfléchit… » avec une durée qui monte | `f7ad3c80` |
| UI-008 | Routes et paramètres en français | `db74a1ca`, `15ec3e9d` |
| UI-009 | `/depth` et profondeur devinée par mots-clés (TUI) | `b17361ca` |
| UI-010 | Quitter avec du travail en cours : rien n'était demandé | `a723f2e1` |

### Ouverts, par écran

Chaque ligne donne la sévérité, le constat et sa cause, puis le lot qui le prend.

**Accueil :**
- P0 · « Waiting for you » mêle d'autres projets dans une vue filtrée (`Evening.tsx:12`, `/api/summary` sans projet). Lot L-truth.
- P0 · Markdown brut `**…**` : `Rich.tsx:21` ne rend que les backticks. Lot L-truth.
- P0 · « 91 livrés aujourd'hui », compté sur `updated_at` (`Home.tsx:79-82`). Lot L-truth.
- P1 · Jalon « 0 sur 13 » et « no date » alors que 91 sur 140 sont faits. Lot L-truth.
- P1 · Deux axes (sections à 760 px, menu de période à droite), saisie « Dis-moi » sur 1532 px. Lot L-home.
- P2 · Tailles hors échelle (11,25 ; 10,42 ; 12,42 ; 17 px), puces du navigateur. Lot L-ds.

**Travail :**
- P0 · Pas pleine largeur à 1920 (`--content: 1180px`) ; la page défile (13 782 px) ; tout est rendu d'un coup ; la fiche entre dans le flux et écrase le tableau (mots coupés à 1280). Lot L-work.
- P0 · Fiche : titre avec backticks bruts, `<input type=date>` et `<select>` natifs, jalon coupé. Lot L-work.
- P0 · Frise vide (aucun élément daté), « En bonne voie » sur un jalon 0/13. Lots L-work et L-truth.
- P1 · Cartes : bord pointillé, « — » vide, jalon répété ; liste : méta désalignée (12 positions x). Lot L-work.
- P1 · Filtre avancé : deux champs « Nom de la vue » (`Advanced.tsx:56`, `Dash.tsx:69`), jargon `milestone:id`. Lot L-work.

**Sessions et En cours :**
- P1 · Liste plafonnée à 1180 px, centrée sur un autre axe que l'en-tête ; 25 puis « Afficher plus » ; un clic navigue (pas de panneau). Lot L-sessions.
- P1 · 13 sessions sur 18 « sans titre » ; « (objective: Phase 2…) » en anglais collé au titre ; durées « 0 min ». Lot L-sessions.
- P1 · « Terminées 18 » en filtre puis en en-tête de groupe ; point de couleur du projet devant l'état. Lot L-sessions.
- P1 · `?state=empty` ignoré, squelette incohérent, page session hors ligne bloquée sur « Chargement… ». Lot L-sessions.

**Session :**
- P0 · Bulle utilisateur vide en tête de chaque fil (`Feed.tsx:324`). Lot L-session-p0.
- P0 · Message utilisateur non rendu en Markdown ; `<task-notification>` XML brut. Lot L-session-p0.
- P0 · Inspect et plan : backticks et `**` bruts, `summary` au style du navigateur, « 0 fichier modifié » faux. Lot L-session-p0.
- P0 · Trois durées différentes pour une même session, « 2510 s ». Lot L-session-p0.
- P0 · « File d'attente » en double ; Entrée redirige. Lot L-session-p0.
- P0 · `/skills` vide alors que 40 skills existent ; `/context` à « 0k / 0k » sur un 422 muet. Lot L-session-p0.
- P1 · Pastilles du dock : 5 hauteurs, 32 contrôles visibles, jargon `claude-sonnet-5-5`, « $0.00 » sur un abonnement. Lot L-session.
- P1 · Feuilles : titres en `<code>` incohérents ; `/permissions` (115 contrôles, chemin répété) ; `/login` jargon, « Se déconnecter » sans confirmation. Lot L-session.
- P1 · Pas au présent une fois finis (« Running a command » ×9), « 1 lines ». Lot L-session-p0.

**Nouvelle session :**
- P0 · Pastilles tronquées avec de la place (`styles.css:2902-2904`). Lot L-session-p0.
- P1 · « 2 places libres » contre « 0 / 1 utilisées » ; `<select>` natif ; « Entrée reprend la première » ambigu ; focus absent de la saisie. Lot L-home.

**Autonomie :**
- P0 · « En pause : tu as arrêté » alors que l'autopilote est actif ; « Reprendre » en double. Lot L-truth.
- P0 · Réglages en vigueur contredisent la feuille de niveau. Lot L-truth.
- P1 · Feuille de niveau hors fenêtre de 9 px, sans voile ; trois axes de colonne selon la page. Lot L-ds.

**Atelier :**
- P0 · Code à 1280 : le chemin recouvre les pastilles ; 15 contrôles en en-tête. Lot L-workshop.
- P0 · PR « 0 ouvertes » alors que GitHub en a 3 (`Prs.tsx:28`). Lot L-truth.
- P0 · Capacité « rien utilisé » alors que le compte est à 88 %. Lot L-truth.
- P0 · Journal › Revue : « 587 livrés », « +28697 % », « 0 % », 111 000 caractères. Lot L-truth.
- P1 · Extensions « 72 actives » mais une section ; colonnes désalignées ; aucun ajout de MCP. Lot L-workshop.
- P1 · Artifacts sans `<main>` ni titre. Lot L-workshop.
- P1 · Système « tout va bien » à 100 % de CPU, 13 « Navigateur N » avec Révoquer, règles brutes. Lot L-settings.
- P0 · Mise en place : `<fieldset>` et radios du navigateur, suggestion contradictoire, « 178 tâches » contre 140. Lot L-workshop.

**Réglages et Permissions :**
- P1 · Deux champs de recherche, l'autonomie à 3 endroits avec 2 vocabulaires, la langue deux fois, Avancé dans Avancé, 94 contrôles. Lot L-settings.
- P0 · Carte « Laisse faire » active alors que la page dit « Équilibré » (`ui/Autonomy.tsx:11`). Lot L-truth.

**Barre latérale et overlays :**
- P0 · Worktrees `pr-*` et dossiers parents listés comme projets (11 entrées). Lot L-truth.
- P1 · Une même icône pour deux entrées ; deux échelles dans le rail ; « STEER » en capitales ; aucun compteur. Lot L-shell.
- P1 · Palette : projets en double en chemin absolu, groupes en capitales, pas les pages d'atelier. Lot L-shell.
- P1 · Aide clavier : espaces avant les deux-points, « Vue: » en français, 40 lignes sans groupes. Lot L-shell.
- P2 · Nouveau projet : contrôles natifs, valeur préremplie « my-project ». Lot L-ds.

**États simulés :**
- P0 · `?state=empty` sur l'accueil : clés brutes `home.hi_am`, `home.calm`. Lot L-truth.
- P1 · `?state=loading` laisse les données affichées ; `charge` et `vide` sans effet selon les pages. Lot L-ds.

**Transversal :**
- P2 · Pas de `scrollbar-gutter` : décalage de 7 px d'une page à l'autre. Lot L-ds.
- P3 · Champs de formulaire sans id ni name : 3 sur l'accueil, 10 sur Travail, 24 sur Réglages ; élément interactif dans un `summary`. Lot L-ds.
- P3 · Variables CSS non définies : `--line`, `--accent`, `--sp-8`, `--s3`, `--st-wait`, `--p` ; 37 tailles de police en px brut ; 16 valeurs de z-index ; 5 familles de menus sans composant commun. Lot L-ds.

## 7. Lots

| Lot | Contenu | Dépend de |
|---|---|---|
| L-ds | jetons (échelle 12 à 24, ligne 36 px), `ui/Panel`, `PageHeader`, `Row`, `Empty`, toast unique et cloche à la place d'Activity | — |
| L-api | `/api/backlog?status&limit&cursor`, `total`, `counts` | — |
| L-truth | chiffres et données faux (ci-dessus) | — |
| L-session-p0 | défauts P0 de la page session | — |
| L-shell | barre latérale façon Linear, palette, aide clavier | L-ds |
| L-home | accueil centré sur la saisie, 3 blocs ; compositeur replié | L-ds, L-shell |
| L-work | Travail pleine largeur, 3 colonnes défilantes, 30 éléments puis la suite, panneau `?item=` | L-ds, L-api |
| L-sessions | Sessions au gabarit de liste, En cours devient un filtre, panneau | L-ds |
| L-session | fil à 720 px, outils groupés, diff dans le panneau, dock à moins de 8 contrôles, feuilles | L-ds |
| L-settings | `/settings` unique, navigation à gauche, Système fusionné, dédoublonnage | L-ds |
| L-workshop | Code, Extensions, Artifacts, Mise en place au gabarit | L-ds |
| L-perf | un flux partagé entre les onglets, squelettes au-delà de 300 ms | — |
| L-guard | base de captures comparée et lint de design bloquants sur `web/` | L-ds |
