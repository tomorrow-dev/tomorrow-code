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
- **Livré le 2026-12-11 :** la base de captures comparée (`pnpm shots:check`, `5caa919b`), Système › Nouveautés
  (`eeed9723`), Montre-moi (`790b7dfa`) et Tout annuler (`8221e197`, `51c670b2`), le coût en heures et en euros
  (`3c10e4a5`, `3ae7cf3f`), la page Compatibilité Claude Code (`371a89cc`), les astuces de découverte (`e641f0d5`).
- **Décidé mais absent :** Niveau de détail ; Ma semaine.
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

### Corrigés par les lots du 2026-12-11

D'après les messages de commit ; seules les pages de la base de captures (`web/app/e2e/shots-baseline/`) ont été
revues à l'écran, en clair et en sombre.

| Écran | Constat | Commit |
|---|---|---|
| Accueil | P0 · « Waiting for you » mêlait d'autres projets | `4a287e8f`, `08b9c443` |
| Accueil | P0 · Markdown brut `**…**` | `872366c0` |
| Accueil | P0 · « 91 livrés aujourd'hui » compté sur `updated_at` | `e23bc7f8` |
| Accueil | P1 · Jalon « no date » | `9a5e5cf5` |
| Accueil | P1 · Deux axes, saisie sur 1532 px | `4ba802ac` |
| Accueil | P2 · Tailles hors échelle | `52fe80c7`, `4a893981` |
| Travail | P0 · Pas pleine largeur, page qui défile, tout rendu d'un coup, fiche dans le flux | `95416318`, `cfdc38ff` |
| Travail | P0 · Fiche : backticks bruts, date et select natifs | `cfdc38ff`, `872366c0` |
| Travail | P0 · Frise vide, « En bonne voie » sur un jalon 0/13 | `95e9f675`, `9a5e5cf5` |
| Travail | P1 · Cartes au bord pointillé, « — » vide, jalon répété | `95416318` |
| Sessions | P1 · Liste plafonnée à 1180 px, « Afficher plus », un clic navigue | `795cd3d3`, `8f3a1c72`, `8d1fae38` |
| Sessions | P1 · Sessions « sans titre », suffixe d'objectif en anglais | `2ec3d786`, `b9511d21`, `1996a1ee` |
| Sessions | P1 · « Terminées 18 » en double, point du projet devant l'état | `795cd3d3` |
| Sessions | P1 · `?state=empty` ignoré, squelette, page hors ligne bloquée | `bb1aed64`, `0f338a98` |
| Session | P0 · Bulle utilisateur vide | `df66f96e` |
| Session | P0 · Message utilisateur hors Markdown, `<task-notification>` brut | `5721b60f` |
| Session | P0 · Inspect et plan bruts, « 0 fichier modifié » | `7c3d6448` |
| Session | P0 · Durées incohérentes, « 2510 s » | `d961b9f8` |
| Session | P0 · « File d'attente » en double, Entrée redirige | `1a5af34a` |
| Session | P0 · `/skills` vide, `/context` à « 0k / 0k » (l'échec est dit) | `a1f971d8` |
| Session | P1 · Dock : 5 hauteurs, 32 contrôles, jargon, « $0.00 » | `c32a02e4`, `3ae7cf3f` |
| Session | P1 · Titres des feuilles en `<code>` | `328628d9` |
| Session | P1 · Étapes finies au présent, « 1 lines » | `a7b37276` |
| Nouvelle session | P0 · Pastilles tronquées | `1a5af34a` |
| Autonomie | P0 · « En pause » avec l'autopilote actif, « Reprendre » en double, réglages contraires | `5a0e6e6e` |
| Atelier | P0 · Code à 1280 : chemin sur les pastilles, 15 contrôles | `a554a69f` |
| Atelier | P0 · PR « 0 ouvertes », Capacité « rien utilisé » | `4a287e8f` |
| Atelier | P0 · Journal › Revue : chiffres faux | `8060a3dc` |
| Atelier | P0 · Mise en place : radios natives, suggestion contradictoire, 178 tâches | `f3d9ebc6` |
| Atelier | P1 · Extensions : compte, colonnes, pas d'ajout de MCP | `0e4546d7`, `5942cb46` |
| Atelier | P1 · Artifacts sans `<main>` | `64ab69d1` |
| Atelier | P1 · Système « tout va bien » à 100 % de CPU, appareils, règles brutes | `f6ff091a` |
| Réglages | P1 · Deux recherches, autonomie à 3 endroits, langue deux fois, Avancé dans Avancé | `43dfc1c5`, `5c4c204f` |
| Réglages | P0 · Carte « Laisse faire » contre « Équilibré » | `87cd569c` |
| Barre latérale | P0 · Worktrees `pr-*` listés comme projets | `e0c3b9e6` |
| Barre latérale | P1 · Icônes, échelles, « STEER », compteurs ; palette sans les pages d'atelier | `c28ad5b7` |
| États simulés | P0 · Clés brutes sur l'accueil vide | `a87e3013` |
| États simulés | P1 · `?state=loading` laisse les données | `842ba21e` |
| Transversal | P3 · Champs sans id ni name (43), lien dans un `summary` | `f1e28f6c` |
| Transversal | P3 · Tailles en px brut, z-index | `4a893981`, `bb179458` |
| Thème | Texte sous 4,5:1 (clair : méta des lignes, actions des tours, badge « À relire ») | `74323976` |

### Encore ouverts

- Accueil · P1 · Jalon « 0 sur 13 » alors que 91 sur 140 sont faits : à revérifier sur l'instance réelle. Lot L-truth.
- Travail · P1 · Liste : méta désalignée (12 positions x), à revérifier. Lot L-work.
- Travail · P1 · Filtre avancé : deux champs « Nom de la vue », jargon `milestone:id`. Lot L-work.
- Session · P1 · `/permissions` (115 contrôles, chemin répété) ; `/login` en jargon, « Se déconnecter » sans confirmation. Lot L-session.
- Nouvelle session · P1 · `<select>` natif, « Entrée reprend la première » ambigu, focus absent de la saisie. Lot L-home.
- Autonomie · P1 · Feuille de niveau hors fenêtre de 9 px, sans voile ; trois axes de colonne selon la page. Lot L-ds.
- Barre latérale · P1 · Aide clavier : espaces avant les deux-points, « Vue: », 40 lignes sans groupes. Lot L-shell.
- Barre latérale · P2 · Nouveau projet : contrôles natifs, valeur préremplie « my-project ». Lot L-ds.
- Journal · P2 · « Plus de filtres » garde le triangle du navigateur ; la colonne de 720 px n'est pas sur l'axe de l'en-tête. Lot L-ds.
- Transversal · P2 · Pas de `scrollbar-gutter`. Lot L-ds.
- Transversal · P3 · Variables CSS non définies (`--line`, `--accent`, `--sp-8`, `--s3`, `--st-wait`, `--p`), 5 familles de menus sans composant commun ; le lint de design fige encore 367 écarts. Lot L-ds.
- Thème clair · `--muted`, `--faint`, `--warn` et `--p3` sont plus sombres que dans `mock.css`, pour tenir 4,5:1 : à reporter dans les maquettes.

## 7. Lots

| Lot | Contenu | Dépend de | État |
|---|---|---|---|
| L-ds | jetons (échelle 12 à 24, ligne 36 px), `ui/Panel`, `PageHeader`, `Row`, `Empty`, toast unique et cloche à la place d'Activity | — | livré (`52fe80c7`, `2ce9d46c`, `c49e34d2`, `443ce2a9`) ; restent les points L-ds ci-dessus |
| L-api | `/api/backlog?status&limit&cursor`, `total`, `counts` | — | livré (`c4ad34b8`, `2882db38`) |
| L-truth | chiffres et données faux (ci-dessus) | — | livré ; « 0 sur 13 » à revérifier |
| L-session-p0 | défauts P0 de la page session | — | livré |
| L-shell | barre latérale façon Linear, palette, aide clavier | L-ds | livré (`c28ad5b7`) sauf l'aide clavier |
| L-home | accueil centré sur la saisie, 3 blocs ; compositeur replié | L-ds, L-shell | livré (`4ba802ac`) ; Nouvelle session ouverte |
| L-work | Travail pleine largeur, 3 colonnes défilantes, 30 éléments puis la suite, panneau `?item=` | L-ds, L-api | livré (`95416318`, `cfdc38ff`) sauf le filtre avancé |
| L-sessions | Sessions au gabarit de liste, En cours devient un filtre, panneau | L-ds | livré (`795cd3d3`, `b5975535`, `8d1fae38`) |
| L-session | fil à 720 px, outils groupés, diff dans le panneau, dock à moins de 8 contrôles, feuilles | L-ds | livré (`a9f0ab6d`, `f5e57b2b`, `c32a02e4`, `328628d9`) sauf `/permissions` et `/login` |
| L-settings | `/settings` unique, navigation à gauche, Système fusionné, dédoublonnage | L-ds | livré (`43dfc1c5`, `5c4c204f`, `f6ff091a`) |
| L-workshop | Code, Extensions, Artifacts, Mise en place au gabarit | L-ds | livré (`a554a69f`, `0e4546d7`, `64ab69d1`, `f3d9ebc6`) |
| L-perf | un flux partagé entre les onglets, squelettes au-delà de 300 ms | — | livré (`4e84ace0`, `06f59ccd`, `842ba21e`) |
| L-guard | base de captures comparée et lint de design bloquants sur `web/` | L-ds | livré : lint (`bb179458`), captures (`5caa919b`), passe sombre et contraste (`74323976`), Lighthouse (`f1e28f6c`) |
