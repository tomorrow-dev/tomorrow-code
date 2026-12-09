# Backlog

> **Archive en lecture seule (décision du 2026-12-09).** Le backlog vit dans `.tmrw/backlog` (`tmrw backlog`, Kanban du web) ;
> ce fichier garde le texte libre et l'historique d'avant la bascule. Ni le pilote, ni le web, ni un agent, ni un skill n'y écrit.
> Le test `crates/tmrw/tests/backlog_archive.rs` échoue si ce bandeau disparaît ou si du code ou une consigne y écrit.

Feuille de route cadrée le 2026-12-01, jusqu'à la bascule. « Fini » = matrice de parité à 100 % (fait,
remplacé ou hors périmètre validé), critères d'acceptation des 7 tranches tenus, bascule proposée.

Règles :
- **Ordre :** stabiliser → banc → parité T1-2 et reste de T3 → T4 → T5 → T6 → T7 et bascule.
- **Fusion :** automatique quand fmt, clippy, les tests des crates touchées et de `tmrw`, et la relecture
  ADR 0017 du diff sont verts. Suite complète et `perf.sh` une fois par lot de fusions, en série. Garde locale
  seule, pas de CI GitHub (décisions du 2026-12-02).
- **Lot :** une section de la matrice ; ses lignes passent à `fait` avec leur preuve dans la même PR. L'agent du lot
  fait sa relecture ADR 0017, se remet sur main et fusionne lui-même (décision du 2026-12-02).
- **Lots indépendants :** en parallèle, 4 au plus, dans les worktrees permanents `slot-1` à `slot-4` (`CLAUDE.md`).
- **Refonte ADR 0017 :** au fil de l'eau, une crate est refondue quand une fonctionnalité la touche.
- **Matrice :** élaguée. Les lignes candidates au statut « hors périmètre » sont proposées avec leur
  raison et tranchées par lots, au départ puis à l'ouverture de chaque tranche.
- **Ouverture de tranche :** un lot de questions de cadrage (ce que ni la spec ni `decisions.md` ne
  tranchent) et une passe d'élagage. **Fermeture :** critères d'acceptation vérifiés dans le vrai binaire.

## Usage quotidien : premium, minimaliste, autonome (cadré le 2026-12-08)

Plan : `~/.config/tmrw/plans/tu-es-l-agent-de-tomorrow-code-eager-lantern.md`. Règle d'interface : ADR 0020 (rien au
repos). Livraison : tomorrow-skills refuse le push direct sur main ; on passe par une branche, une PR, puis
`gh pr merge --rebase` aussitôt. Déjà livré : restauration de 95544dec, minimalisme TUI et web (#17), objectifs et
tickets (#20), arrière-plan et parallélisme (#21).

**Travail arrêté le 2026-12-08, commité dans des worktrees mais pas encore fusionné** (se remettre sur main, garde,
PR) :
- [ ] Garde complète au vert (`~/.cache/tmrw-work/fixes`, 6 commits) : conflit `-i` de `tmrw purge`, snapshot
  `web_bindings` avec `set_goal`/`clear_goal`, ligne de dossier retirée de la sortie Bash passée en fond, file de
  sessions qui suit la machine en `maxConcurrent: auto`, `cargo fmt`, lints clippy. Relancer clippy et les tests
  complets avant de fusionner.
- [x] Connecteurs de tickets (livrés sur main le 2026-12-09 : `crates/tmrw-work/src/{command,projects,linear,jira}.rs`, tests de contrat `crates/tmrw-work/tests/command.rs` ; reste : essai sur les vraies API, jetons à fournir, voir `a-trancher.md`) (`~/.cache/tmrw-work/trackers`, 3 commits) : `cmd:` (JSON sur stdin/stdout),
  GitHub Projects v2, Linear, Jira, formulaire « Connecter », pilote sur toutes les sources. Pas encore éprouvé sur
  les vraies API.
- [x] Parité web (livrée sur main, vérifié 2026-12-09 : `/permissions`, `/memory`, `statusLine`, `!`, `/login`, écran de confiance : lignes « fait » de `parity.md` l.554-600 ; restes ligne par ligne dans la section « TUI → web » : `statusMessage` d'un hook, ressources MCP par `@`, usage des skills au journal, page pleine de `/context`) (`~/.cache/tmrw-work/webparity`, 3 commits et 10 fichiers non commités) : édition et portée de la
  règle proposée (`e`), commandes du TUI dans la zone de saisie, `/memory`. Reste à finir : pages `/permissions`
  et `/memory`, statusLine, commandes `!` avec sortie enregistrée, `/login`, écran de confiance du dossier, et les
  lignes « à faire » de `parity.md`. Budget JS du premier chargement à surveiller.

**À faire**
- [x] Minimalisme, restes TUI : tâches de fond finies cinq secondes dans la pile, ligne de mission absente au
  repos, bandeau du démon sans service discret (grisé, seulement hors tour), `$` du récap de tour seulement à partir de
  1 $ (seuil `RECAP_COST_FLOOR`, à confirmer), touches de Ctrl+O derrière `?` (liste complète dans un pager).
- [x] Minimalisme, restes web : réglages d'autocompaction repliés, pastilles compte et effort fusionnées (compte nommé
  seulement s'il y en a plusieurs), puces et blocs « par projet » masqués pour un projet unique.
- [x] Objectifs, restes : écritures GitHub depuis le web déjà acceptées d'avance (`Work::ask`, `approve_next`) ;
  profil de garde en vigueur dans « Avancé » (`Project.guard`) ; `/objective [nom [auto|night|off]]` dans le TUI ;
  `tmrw goal|ticket|pilot` en CLI ; éléments à toi listés dans `/status`.
- [x] « En cours » web : journal de la commande en direct (`/api/session/task`, relu toutes les 2 s) au lieu d'un lien
  vers le journal de session ; les sous-agents gardent le lien.
- [x] Notifications push : sur blocage (question, permission, échec) et sur objectif terminé (`batch`) seulement ;
  `progress` n'existe plus (la clé de config `notifications.push.progress` reste acceptée, sans effet).
- [ ] Maquettes premium (`glow-up`) : design system et 3 écrans (chat, objectifs, usage), à valider avant de les
  produire.
- [x] Vitesse perçue mesurée : première saisie ≤ 50 ms, aucun spinner de plus de 300 ms sans texte, ouverture de
  session instantanée, flux sans saccade ; le web en banc aussi. Fait : tests de `view.rs` (première image
  < 50 ms en médiane, jamais de spinner sans mot) ; `bench/perf.sh` chronomètre l'écran du TUI (première image, ouverture d'une session de
  1 000 tours ≤ 100 ms, flux p99 ≤ 16 ms ; base refaite) ; banc web `e2e:spinners` (aucun placeholder > 300 ms sans mot). Le démarrage du
  processus TUI sous pty n'est pas chronométré.
- [x] Audit A1-002 (fait : `24bef07a`, la raison du « Go » est dite dans la note du pilote) et `tmrw update` qui relance le démon (fait le 2026-12-09 : `update::update` redémarre le service installé après une installation). (A1-003 fait :
  `agent_lines` lisait les lignes du journal comme des messages entiers au lieu des blocs seuls.)
- [x] Docs : `autonomous-work.md` (limites à jour : plus que `tmrw update` sans redémarrage du daemon), `CLAUDE.md` à 77
  lignes et déjà à jour (livraison directe, décision du 2026-12-03). Reste : recaler `parity.md` sur le code et les tranches 5 de ce fichier.
- [x] Rejouer en conditions réelles : chaque friction rencontrée devient un ticket « dogfood », corrigé le jour même.
  Fait le 2026-12-09 : `bench/autonomy-dogfood.sh` rejoue la prise de quatre items sans réseau (démon isolé, modèle scripté
  `bench/autonomy-mock.py`) ; quatre frictions corrigées avec test (liste `after: [..]` lue comme vide, notice de session
  terminée qui arrête le pilote, dossiers de travail listés dans la carte du backlog, période « aujourd'hui » à 0) ; restes
  `d0g1` (projets et `ticket` des sessions dans le snapshot) et `d0g2` (liste `delivered` du snapshot) dans `.tmrw/backlog`.

## Phase 0 : stabiliser (faite le 2026-12-01)

- [x] Train web #105, W0-W13 : rebasé sur main et fusionné par avance rapide (`f57285d`), PR empilées fermées.
- [x] #147 points d'arrêt écrits dans les octets, #149 messages système et effort par message (lot 5).
- [x] #150 lot 7 de l'ADR 0018 (relais, chapitres, `/full`, maintien au chaud, échelonnement) ; l'héritage du
  préfixe par les forks passe en tranche 4 (`/fork`, `/subtask`).
- [x] #78 corrections Gemini et catalogue.
- [x] Suites de refonte #151 (MCP, #94), #152 (sandbox, #91), #153 (`allowed_tools`, #98).
- [x] #156 « database is locked » : `journal_mode = WAL` réessayé sur `SQLITE_BUSY` à l'ouverture.
- [x] #157 garde de perf déterministe (provider scripté sans parcours de l'historique, `malloc_trim` avant
  les fenêtres, pic du tour seul à 5 %, pic concurrent contre une cible absolue) ; base refaite au repos.
- [x] Docs : backlog réécrit, `parity.md` à jour des fusions, totaux corrigés (#148).
- [x] Élagage de la matrice (2026-12-01) : 62 lignes au statut `hors périmètre` (doublons, Codex et opencode,
  entreprise, IDE et tiers), à faire 361 → 303 (tranche 1 : 16 → 10, 2 : 113 → 96, 3 : 109 → 91, 4 : 41 → 40,
  5 : 24 → 23, 6 : 26 → 21, 7 : 32 → 22). Reste à trancher à l'ouverture de la tranche 6 : cloud et extras de
  l'autonomie.
- [x] CI GitHub en `startup_failure` depuis #145 : workflows retirés, garde locale seule (2026-12-02).

## Phase 1 : banc contre `claude -p` (#87), porte avant T4 (franchie le 2026-12-01)

- `claude -p` 2.1.330 : 16/21, 0,124 $ médian par réussite. `tmrw` après #162 : 18/21, 0,068 $ (−45 %).
- Reste : valider les 9 tâches Rust du corpus (`bench/validate.sh --all`), refaire le banc à chaque tranche.

## Phase 2 : fin de T1, T2 et T3 (en cours)

Reste à faire : `docs/internal/parity-totals.sh`. Un lot = une section de `docs/internal/parity.md`, lignes T1 à T3, en commençant par
ce qui sert au quotidien (décision du 2026-12-02 : tout garder, prioriser). 4 lots à la fois, pris dans l'ordre.
Dans chaque section, les lignes propres à Codex ou au fork, et le cosmétique, attendent le balayage final (P2).
Livraison rapide (décision du 2026-12-03) : push direct, garde `cargo check`, matrice synchronisée en fin de phase ;
le lot 15 du cadrage passe après la phase 3.

### Remise à plat

- [x] Matrice synchronisée avec main, totaux recomptés ; plan de A à Z dans ce backlog.
- [x] #179 (hooks 6) et #183 (hooks 7) fusionnés, après relecture ADR ; lot vérifié (suite complète, `perf.sh`).
- [ ] #182 (worktrees) : tenu par une autre session.
- [x] Issues ouvertes triées : aucune entièrement couverte, chacune rattachée à un lot ci-dessous.
- [x] Tests : fuite des settings du développeur dans les tests (#185), #175 (#185), #161 (#186) ; issue du stub
  « unchanged » de `Read` ouverte (#187).
- [ ] Valider les 9 tâches Rust du corpus (`bench/validate.sh --all`) : sur `build-host`, injoignable le 2026-12-02.

### Pilotage du développeur non technique (prioritaire, décision du 2026-12-08)

Détail : `docs/internal/decisions.md`, de « Pilotage : le développeur non technique en arrière-plan » à « Versions ».
Ordre de livraison (décision du 2026-12-08 : après P5, P4c, P2, P3, P11, P14, puis le reste) ; chaque écran passe la recette de « Finition » (captures 375/1024/1440 clair et sombre,
Lighthouse ≥ 95, clavier complet). TUI et web dans le même lot.

- [x] P1. Design system : jetons (couleurs d'état uniques partout, espacements, rayons, ombres, Inter + JetBrains
  Mono embarquées, icônes Lucide), composants (ligne, carte, bouton, badge d'état, barre de progression, feuille
  mobile, palette Ctrl+K), états vides, squelettes stables, erreurs ; clair et sombre. Banc de captures de référence
  et test « DOM au repos » (aucune mutation sans événement) dans `e2e`. Livré : jetons d'état (`--st-*`), échelles d'espacement
  (`--sp-1..6`), de rayons (`--radius*`) et trois ombres (`--shadow-menu|pop|modal`) appliquées à toutes les feuilles, Inter et
  JetBrains Mono embarquées, icônes Lucide inline, composants, squelettes avec leur mot, bancs de captures et de repos. Reste humain :
  la validation des maquettes (`glow-up`).
- [x] P2. Accueil : « Aujourd'hui : N livrés · N en cours · N qui t'attend », boîte « à toi », liste « En cours » (une
  ligne vivante par élément : projet, titre, étape en mots simples, progression, temps restant), fil « Livré
  aujourd'hui », une ligne par jalon actif ; tous projets confondus. TUI : compteurs dans le pied, liste dans `/status`. (Web fait ; TUI : « à toi : N » dans le pied fait, liste dans `/status` : reste.)
- [x] P3. Décision sur téléphone : un écran, question en mots métier, recommandation pré-sélectionnée et son pourquoi,
  ce que change un non, « OK / Autre choix / Plus tard », détails repliés ; lot de décisions en une notification,
  « tout accepter ». TUI : `/inbox`, « à toi : N » dans le pied. (Web fait ; TUI `/inbox` et « à toi : N » fait.)
- [x] P4. (vérifié 2026-12-09 : `tmrw-work/src/tracked` fichiers, rang et archive par jalon `archive_milestone`, `tmrw backlog check`, index relu à chaque requête `daemon/backlog.rs`, transitions en un commit groupé `daemon/transitions.rs`) Moteur de backlog : `.tmrw/backlog/<id>-<slug>.md` et `.tmrw/roadmap/<id>.md` (frontmatter, rang
  fractionnaire, id base32 court, archive par jalon), index du daemon, `tmrw backlog check` ; statut d'exécution dans le
  daemon, transitions écrites sur `main` en un commit groupé.
- [x] P4c. (première moitié faite) Pilote sur le nouveau backlog (décision « Pilote, backlog et roadmap : consolidation ») : champ `after` et
  `pilot` dans `tracked`, source `TrackedStore` derrière `TicketSource`, refus de deux sources, `tmrw backlog import`,
  réglage du pilote lu dans le jalon, id d'élément dans branche et PR, critères prouvés comme condition de fusion.
  Skill `backlog` embarqué dans le binaire (format, commandes), avec un test qui échoue si le format décrit s'écarte du
  parseur ; les méthodes génériques (critères, découpage) restent dans `tomorrow-skills`.
- [x] P5. Vues Kanban (Proposé, À faire, En cours, Prêt à tester / Livré) et Roadmap (Maintenant, Ensuite, Plus tard ;
  jalon avec progression, date prévue, appétit), glisser-déposer téléphone compris ; la page Objectifs y fusionne.
- [x] P6. Barre « Dis-moi » (texte, voix sur téléphone) : créer, réordonner, mettre en pause, répondre ; action
  montrée avec « Annuler », aperçu avant suppression ou action en masse ; formulaires simples pour le détail.
- [x] P7. Exécution du backlog : prise dans l'ordre, critères d'acceptation écrits par l'agent (acceptés sans réponse),
  propositions dans « Proposé », signalement des conflits de priorité ; branche et PR portent l'id ; GitHub par `gh`
  (PR, checks, Actions, commits). Déjà livré (P4c, P14) : prise dans l'ordre, critères écrits et prouvés, id dans
  branche et PR, `gh` (PR, checks, relance des Actions, commits dans la chronologie). Livré ici : `tmrw backlog add`
  (ce qu'un agent découvre devient un élément « Proposé », sans notification ni réordonnancement ; dit dans le skill
  `backlog`) et conflits de priorité (`PriorityConflict`, dépendance inversée) avec leur proposition dans la carte du
  jour de l'accueil (`GET /api/summary`, `conflicts`), et conflit « jalon qui dépassera son appétit » (`AppetiteConflict` : date de
  prise du premier élément du jalon lue du journal de productivité, jours écoulés > appétit avec des éléments restants,
  proposition de couper le périmètre ou d'allonger l'appétit).
- [x] P8. (code livré ; captures : voir P8b) Livraison : fusion seule quand tests et revue d'agent sont verts, contrôle de la prévisualisation après
  fusion, annulation automatique si `main` casse, « Annuler » en un geste ; lien de prévisualisation et captures
  avant/après (données de démo, en local) par élément. Déjà livré (P4c) : fusion seule si chaque critère a sa preuve
  et la revue à froid est verte. Livré ici (`daemon/delivery.rs`) : après la fusion, le commit est gardé et les
  vérifications du projet (`tomorrow.proofs`) tournent sur la branche par défaut ; si elles échouent, la fusion est
  annulée (`git revert` poussé), l'élément passe en Bloqué avec la commande en cause et une note le dit ; « Annuler la
  livraison » sur la carte Kanban d'un élément livré (`backlog_undo`) fait la même chose en un geste, l'élément
  retourne à « À faire » avec la raison. Livré ensuite : contrôle d'une prévisualisation déployée (`.tmrw/delivery.json`
  `{"preview": url}`, appelée 3 fois à 10 s d'intervalle après des vérifications vertes ; sinon une note dit qu'elle ne
  répond pas, sans annuler la fusion). Réglage `delivery.check` (commande unique) : voir `a-trancher.md`.
- [x] P8b. Skill `run` (lancer l'app et montrer le changement en marche, d'après Claude Code) : il fournit les captures
  avant/après et le lien à tester de P8, et sert de preuve de livraison par élément.
  Livré : le skill `run` embarqué décrit la preuve de livraison (`.tmrw/proofs/<id>/` : `before.png`, `after.png`,
  `result.md` avec le lien à tester et une phrase sans mot technique) ; le script par défaut de l'élément
  (`item_default.js`) a une phase `Show` qui le suit, le dossier lui est passé (`args.proof`). Livré ensuite : le dossier de preuve porte l'id
  de l'élément ; la carte Kanban affiche le lien de prévisualisation, la phrase, le lien à tester et les captures
  avant/après (`GET /api/backlog/proof`) ; `/inbox` du TUI liste les éléments à essayer avec phrase, lien et dossier des
  captures.
- [x] P9. Résumé du soir (18 h, réglable) : livré avec liens, en cours, ce qui attend, « décidé pour toi » annulable,
  temps gagné estimé ; notification et carte en tête de l'accueil. Nouveautés après mise à jour : section du CHANGELOG
  embarquée, bloc sous le logo du TUI, carte web, `/release-notes` et alias `/changelog`.
  Livré : carte web du jour en tête de l'accueil (livrés, premier coup, délai médian, repos, coût) et « Quoi de neuf »
  avec « Compris » (`GET /api/summary`, `POST /api/summary/seen`) ; horaire réglable (`evening.json`, 18:00 par défaut,
  `POST /api/summary/at`, champ heure dans la carte) et notification Web Push « Résumé du soir » une fois par jour ;
  blocs « En cours », « Ce qui attend » et « Décidé pour toi » (décisions réglées par le délai, « Annuler » la remet
  en attente : `POST /api/summary/undo`) ; temps gagné estimé (max(30 min, 6 × délai) par élément livré) ; bloc du TUI
  (ligne « Résumé du jour » au démarrage). Reste : l'annulation ne défait pas ce que la session a déjà appliqué (voir
  `docs/internal/a-trancher.md`).
- [x] P10. Navigation : Accueil, Roadmap, Réglages ; sessions, PR, code, extensions et système sous « Atelier ». Aucun
  mot technique dans le pilotage ; visite guidée de 3 bulles au premier lancement. (Web : rail et feuille mobile
  « Atelier » repliable, visite `Tour.tsx` gardée dans `localStorage` ; les bancs la sautent sauf `?tour`. `e2e` rouge
  seulement sur `/api/summary` 404 : binaire du faux daemon périmé, à reconstruire.)
- [x] P11. Premier lancement d'un projet : roadmap proposée d'après le dépôt (README, issues, TODO, tests en échec,
  dépendances), court entretien si l'information manque ; rien ne part avant validation. (Dépôt lu : README/TODO, commentaires, issues ; tests en échec et dépendances : par le skill `/roadmap`, pas en code.)
- [x] P12. Productivité : parallélisme calculé (RAM, CPU, disque, quotas), enchaînement sans attente, préparation des
  éléments suivants, modèle par tâche avec escalade, cache de compilation commun et tests ciblés, nettoyage disque
  automatique, reprise sans perte et mise à jour du daemon sans attendre les tours.
  Livré (2026-12-09) : parallélisme calculé de bout en bout par `Admission` (cœurs, RAM, disque, fenêtres de quota ;
  `Load::disk_short`) ; enchaînement au battement suivant la fin d'un nœud ; worktree du premier PR en attente préparé
  d'avance (une seule place, jamais un doublon à l'admission, rien si le disque est court) ; nettoyage des `target` des
  worktrees inactifs (`daemon/build_cache.rs` : jamais sous 2 h d'inactivité si le disque est court, balayage horaire
  à 24 h, jamais un nœud en cours, chaque suppression une ligne `build_cleanups` du journal). Cache de compilation :
  mesuré (`cargo check -p tmrw-worktree`, à froid 53 s ; `CARGO_TARGET_DIR` commun vu d'un autre chemin 46 s ; copie
  de `deps`/`.fingerprint`/`build` 49 s, 269 Mo) : gain de 7 à 13 %, car les crates du dépôt se recompilent à chaque
  chemin ; le dossier commun sérialise les builds par son verrou. Décision : pas de cache commun ; le pool de worktrees
  chauds garde déjà `target` entre deux branches. Livré ensuite : sans preuve de plugin, la garde lance les tests des
  paquets touchés (`cargo test -p`, `npm --prefix … test`), pas le workspace (`daemon/targeted.rs`) ; reprise sans perte :
  les sessions sont adoptées ou relancées par `Jobs::recover`, les worktrees préparés sont gardés dans `places.json` et
  retrouvés par leur nœud ; mise à jour du daemon sans attendre les tours (les gardiens gardent les workers, le nouveau
  daemon les adopte) ; la place préparée d'un nœud annulé avant son départ retourne au pool.
- [x] P13. Mode externe : connecteur GitHub Projects (miroir, la source gagne, écritures ciblées, tests de contrat),
  import ponctuel ; Linear et Jira ensuite. (tmrw-work: sources externes livrées)
- [x] P14. Autopilote en workflow (décision « Autopilote : un script de workflow par élément ») : correctif de « Go » qui
  ne lance rien (A1-002) et de l'état au repos passé en `Done`, puis nœud de graphe dont le travail est un script de
  workflow (modèle par défaut remplaçable par projet), `/batch` et workflows sur ce chemin, concurrence adaptative,
  échelle d'escalade, journal de productivité (délai, premier coup, coût, inactivité) dans le résumé du soir.
  Livré (tranche 1) : « Go » sans élément à prendre dit pourquoi dans la note du pilote (A1-002) ; l'état au repos
  n'est plus `Done` (`web.rs` `row`) ; échelle d'escalade déjà en place (2 essais moyen, fort, superviseur) et
  l'élément parqué par le superviseur passe en Bloqué avec sa raison ; journal `productivity.jsonl` (début, livraison,
  premier coup, coût, modèle) et son calcul de débit, délai médian et inactivité. Livré (tranche 2) : le nœud PR du
  graphe (donc chaque unité de `/batch`) est un job `tmrw workflow` dont le script par défaut (`item_default.js` :
  implémenter, vérifier, relire à froid, corriger) est remplaçable par `.tmrw/workflows/item.js` du projet ou
  `~/.config/tmrw/workflows/item.js` ; le moteur garde admission, échelle de modèle, garde et fusion. Reste : les
  workflows lancés à la main (`tmrw workflow --bg`) ne sont pas encore des nœuds du graphe.
  Livré (tranche 3) : concurrence adaptative (`Admission` compte cœurs, RAM, disque et fenêtres de quota) ; réglage d'après
  le journal (`Productivity::tuning` : un nœud de moins si moins de la moitié des 8 derniers passent du premier coup,
  exécuteur au modèle fort d'emblée si le moyen passe rarement du premier coup) ; résumé du jour lu du journal
  (`GET /api/summary`, carte en tête de l'accueil web). Livré (tranche 4) : jeton de builds lourds (`tmrw-tools/src/heavy.rs` :
  2 places au plus par machine, verrous de fichiers partagés entre sessions ; réglage `delivery.heavyCommands`, défaut
  `cargo build|test|clippy|check|nextest`, `docker build`, `pnpm build` ; la commande attend sa place et le dit) et
  workflows lancés à la main (`tmrw workflow --bg`) enregistrés comme nœuds `adhoc` sans PR, réglés par l'exécutant
  (`daemon/adhoc.rs`, `settle_adhoc`).
- [x] P15. Skills proposés en fin d'élément (`.tmrw/skills-proposed/`, validés en un geste).
  Livré : phase `Learn` du script par défaut (0 à 2 skills, jamais de réécriture d'un skill existant) ;
  `tmrw skills proposed|accept <nom>|reject <nom>` (accepter déplace vers `.tmrw/skills/`, rejeter supprime).
  Livré ensuite : « Garder / Écarter » en haut du Kanban web (`keep_skill`, `discard_skill`) et dans le TUI
  (`/inbox` les liste, `/inbox keep <nom>` / `/inbox discard <nom>`).
- [x] P16. Passerelle Telegram (après P3) : carte de décision et résumé du soir. Livré : `channels.telegram`
  (`{token, chat, summaryAt}`, `crates/tmrw/src/daemon/telegram.rs`) : carte OK / Autre choix / Plus tard par décision
  (boutons d'options ou réponse en texte à la carte), notices en texte, résumé du soir du journal de productivité à
  18:00 par défaut, mêmes règles `notify` et heures calmes, seul le chat configuré est écouté. Reste : test de bout
  en bout contre un faux serveur Telegram.
- [x] P17. Dogfooding : le backlog de tomorrow-code sur `.tmrw/backlog` (après P4c et P5).
  Livré : `tmrw backlog import` garde désormais la section et le parent de chaque ligne dans le corps de l'élément ;
  `.tmrw/backlog` et `.tmrw/roadmap` de ce dépôt sont importés de ce fichier, qui reste l'archive du texte libre et de
  l'historique. Reste : la bascule (question dans `docs/internal/a-trancher.md`, « Dogfooding P17 »).
- [x] P18. Page « Preuves » du README : banc de compatibilité Claude Code, perf, console propre, mise à jour par la garde
  nocturne. Livré : `bench/proofs.sh` écrit `docs/proofs.md` (taux des suites hooks, skills et plugins, base de perf,
  `e2e:errors`, totaux de parité), lié depuis le README ; `release/nightly.sh` la réécrit et la pousse après une garde
  verte. Reste : première génération complète (`bench/proofs.sh`) par la nightly, la page committée est celle sans
  exécution des suites.

### Rigueur et TUI épuré (prioritaire, décision du 2026-12-08)

Détail : `docs/internal/decisions.md`, « Rigueur, console propre et TUI épuré ».

- [x] Q1. Garde console dans `e2e/cdp.ts` (console, exceptions, 4xx/5xx, requêtes perdues) pour tous les bancs ; le faux
  daemon répond à toutes les routes appelées ; corrections de ce qu'elle révèle.
- [x] Q2. Contrat d'erreur : cartes d'erreur avec « Réessayer » sur chaque page, banc `e2e:errors` (500, 404, coupure).
- [x] Q3. Remontée : journal des erreurs client dans le daemon, ligne par erreur dans Système, bouton « Signaler » (issue
  préremplie par `gh`). Test e2e livré : `pnpm -C web/app e2e:problems` (erreur provoquée, retrouvée dans Système avec « Signaler »).
- [x] Q4. TUI épuré : sans marge gauche, saisie entre filets, ligne d'état minimale, agents en bas, appels d'outils
  empilés en ligne résumée dépliable ; `/status` pour le détail.
- [x] Q5. Aucune écriture dans les fichiers d'un autre outil : audit de tous les points d'écriture (`.claude/scheduled_tasks.json`, règles de permission, mémoire, init…), déplacement vers `.tmrw/` et `~/.config/tmrw/`, priorité des réglages de tmrw, test de garde sur dossier et HOME témoins.
- [x] Q7. Connexion propre à tmrw (décision « Jetons OAuth des autres outils ») : `TokenFile::write` n'écrit plus dans
  `~/.claude`, `~/.codex`, `~/.gemini` ; amorçage en lecture seule, jetons et renouvellement dans
  `~/.local/share/tmrw/auth.json` (décision mise à jour ; audit des hooks et de `/fewer-permission-prompts` : rien
  n'écrit chez un autre outil, test de garde `foreign_files` étendu à `/fewer-permission-prompts`).
- [x] Q8. Garde rouge connue : `reference.rs` et `cli::tests::the_completion_of_each_shell_covers_the_commands_and_options`
  (conflit clap `-i` de la commande `purge`), `external::tests::the_setting_chooses_the_tools` ; `tmrw docs reference`
  à relancer.
- [x] Q9. Jetons par agent dans le pied du TUI : `SubagentUsage.agent` (id de l'agent, absent pour un appel fait pour la
  session) et jetons sur la ligne de chaque tâche de la pile.
- [x] Q10. Débordement de l'accueil web (P2/P3) : la grille `.hm` s'élargissait au contenu le plus long (page de 13 000 px
  avec le scénario `extreme`) ; colonne `minmax(0, 1fr)`, bancs `e2e:overflow`, `rest`, `errors`, `smoke` verts.
- [x] Q6. Bancs navigateur plus rapides : un seul parcours (console, débordement, repos), `vite preview` au lieu du serveur
  de dev, attentes sur événement plutôt que délais fixes, ports par banc pour en lancer deux en parallèle ; garde réduite
  par lot (le banc concerné), complète à la garde nocturne.

### Retours d'usage (prioritaire, décision du 2026-12-06)

Détail : `docs/internal/decisions.md`, « Retours d'usage : file, sous-agents, récit du TUI ». TUI et web dans le même lot.

- [x] U1. Boucle : le sandbox ignore un chemin absent au lieu d'échouer (`…/.claude`) ; une erreur d'outil revient au
  modèle sans figer la boucle ; tout arrêt de sous-agent est journalisé et notifié au parent. Rejouer le cas `d9ed2007`.
- [x] U2. File : point sûr élargi (fin de chaque outil, fin du streaming), latence mesurée avant et après ; messages en
  attente en bulles grisées en bas du récit, jamais en compteur.
- [x] U3. Sous-agents : ligne vivante par agent (action en langage humain, durée, dernier outil, état coloré) et récit
  complet en direct (Ctrl-T ou Entrée, clic dans le web).
- [x] U4. Historique : les tours finis gardent demande et réponse ; seules les étapes d'outils se replient.
- [x] U5. Titres : libellé humain par outil, champ `description` écrit par le modèle sur chaque appel, repli par
  règle ; plus aucun nom d'outil brut dans le récit.
- [x] U6. En-tête Horizon en tête du récit, qui défile avec lui.
- [x] U7. Démon : installation proposée par le TUI, la PWA et `tmrw doctor` quand un démon `transient` tourne sans
  service ; `tmrw daemon install` reprend la main du démon `transient` (sessions transmises) ; activation par socket
  systemd du port web ; l'unité garde `--log-file`. À placer juste après U1.

### Versions automatiques (décision du 2026-12-06)

- [x] R1. Versions : SemVer + compteur nightly, prochaine version calculée depuis les commits conventionnels,
  `release.sh` sans argument de version (commit `Cargo.toml` + `CHANGELOG.md`, tag), `-dev+sha[.dirty]` et commit/date
  dans `tmrw --version`, `release/install-dev.sh`, tri correct par la mise à jour du daemon.

### Mode auto dans Shift+Tab (décision du 2026-12-06)

- [x] M1. `auto` dans le cycle après `plan`, accord unique retenu, saut motivé quand le classifieur manque ; web.

### Rendu du fil dans le web (décision du 2026-12-06)

- [x] F1. Markdown GFM partout (messages, plans, exports) et fil « lecture façon Claude.ai » (colonne, bulles, étapes
  sur une ligne, sorties repliées sans défilement imbriqué, actions au survol).

### Audit complet (décision du 2026-12-06, après W1 à W6, M1, F1)

- [x] A1. Audit du web et des parcours clés du TUI selon `docs/internal/decisions.md`, « Audit complet du web et du
  binaire » ; livrable `docs/internal/audit-web-2026-12.md`, puis cadrage des corrections.

### Charge cognitive et usage intensif (décision du 2026-12-06)

- [x] G1. Garde verte (fmt), mise à jour jamais à rebours, `doctor` sans panique, tests isolés du journal réel.
- [x] P1. État poussé (événements, 30 min, notification) et ligne fixe d'avancement au-dessus de la saisie.
- [x] P2. Pilote actif par défaut, parallèle jusqu'aux places, arrêt sur exception ; Entrée sur saisie vide = « go ».
- [x] P3. Quota géré : wrap-up à 85 %, bascule de compte, file « après réouverture » et reprise seule.
- [x] P4. Web Push chiffré (VAPID), réponses depuis la notification.
- [x] P5. Preuve obligatoire au « fait », « non vérifié » en ambre.
- [x] P6. Flotte multi-outils en lecture (Claude Code, opencode/syacode) et « Reprendre dans tmrw ».
- [x] P7. Serveurs MCP relancés quand ils tombent, état visible.
- [x] P8. Restes de P1 à P7 (P8a, P8b, 2026-12-06).
- [x] P9. Restes de P8 (code). Essais réels (Web Push, flotte externe, bascule de compte) : dans l'audit A1 et B1.
- [x] A2. Corrections de l'audit (`docs/internal/audit-web-2026-12.md`) : P0 A1-001 corrigé (`0e1586d0`), P1 A1-005 à A1-007 Livré : A1-011 (bilan d'interruption limité au tour coupé), A1-038 (titre du pilote sans objectif vide), A1-020 (placeholder de la saisie de la Vue raccourci ; l'aide du compositeur n'existe plus dans le web) ; Passe sur le web réel faite le 2026-12-09 (`pnpm -C web/app e2e:real` : daemon réel isolé, build avec front) : console propre, aucun débordement, bandeau « Hors ligne » corrigé (A1-017), retard du premier rendu corrigé (A1-020, `/api/system` sondait le socket du daemon sur un thread du runtime). Restes cadrés dans `docs/internal/a-trancher.md` (A1-012, A1-023, A1-025/026).
  corrigés (`6757ce1d`, `0228e784`, `1dd4c284`), A1-002 à A1-004 prêts dans slot-4 (push à autoriser) ; restes : une
  session au repos passe en `Done` (risque de push « fin » à chaque tour), cause d'un fil de sous-agent vide (A1-003), raison de « Go » sur la ligne du TUI (A1-002), A1-008 et suivants : A1-021 (états de session), A1-037, A1-039 livrés, le reste listé et cadré dans `a-trancher.md` (2026-12-09) ;
  A1-008 à A1-011, A1-014 à A1-016, A1-018 à A1-020 traités le 2026-12-09 (A1-009, A1-010 déjà livrés avant ; restes : cause des « 13 édits » de A1-011 non reproduite, A1-020 : saisie de la Vue à 390 px à revoir au navigateur) ;
  livrés le 2026-12-09 (audit web) : A1-022, A1-024, A1-027, A1-028, A1-031, A1-032 à A1-036, A1-038, A1-040 ; `?p=` par nom court, `tmrw update` redémarre le service installé, `Project.slots` (`e6eeea52`) ; puis une passe de l'audit sur le web réel (Web Push, flotte,
  bascule de compte, PWA, hors ligne) avec un build qui embarque le front.
- [x] T1. Web d'un VPS sur son tailnet (décision du 2026-12-07) : `install.sh` et `tmrw daemon install` proposent
  `tailscale serve` (HTTPS, tailnet seul), ajoutent le nom à `web.allowedHosts`, donnent le lien d'activation de Serve
  et réessaient seuls ; guide VPS à jour. Livré (`e66adda6`, `c821e052`, `e01653dd`). Reste : `install.sh` sur un service déjà installé
  ne propose pas Serve ; le VPS de sam une fois Serve activé par sam.
- [ ] B1. Bascule : garde verte 3 jours, A1 sans P0/P1, semaine d'usage exclusif avec retours consignés.

### Restes des lots du 2026-12-06

- [x] W6b. Ensembles de PR : branches de chaque dépôt dans des worktrees de session, jamais `git switch` dans la copie
  de l'utilisateur ; livraison aussi quand la session est inactive ; choix des dépôts au TUI.
- [x] X1. TUI : ligne d'attente avec la commande quand il n'y a pas de `description` ; ambre immédiat d'un sous-agent
  qui attend une permission (rattachée à l'agent par le core) ; version `TMRW_VERSION` dans l'en-tête et partout où
  `CARGO_PKG_VERSION` sert d'identité ; offre d'installation du service par une touche dans l'écran (U7).
- [x] X2. Web : en-tête de session sans débordement sur mobile, panneau latéral sans recouvrir le fil, bouton Copier
  des blocs de code, détail gris sous le titre d'étape, version dans l'en-tête du fil, offre du service dans toute
  l'app, `--dev` et cause d'échec dans « Ajouter un hôte ».
- [x] X3. Core : fin d'un sous-agent journalisée même à la sortie du processus ; notification de reprise aussi pour les
  sessions rouvertes par `for_switch`.

### Projets, groupes et hôtes (décision du 2026-12-06)

Détail : `docs/internal/decisions.md`, « Projets, groupes et hôtes ». Nouveau sous-système : W1 pose le modèle et la
migration, la suite en dépend. TUI et web dans le même lot.

- [x] W1. Modèle : registre des projets (identité par remote git, copies par hôte, archivage), groupes (dossier, org,
  confirmation unique), migration depuis la liste déduite du journal ; dossiers conteneurs jamais projets.
- [x] W2. Création et import : `tmrw project new|add|clone`, `/project`, « Nouveau projet » du web, ajout d'office
  signalé au lancement dans un dépôt inconnu (touche pour retirer), propositions issues du journal ; verrou du registre.
- [x] W3. Groupes : vue filtrable, budget, places, couleur ; contexte partagé (`CLAUDE.md`, skills, réglages) ; lien
  org GitHub (lister, cloner, créer).
- [x] W4. Hôtes : bootstrap complet par `tmrw remote add` et Système > Hôtes (binaire signé, service, mises à jour,
  comptes).
- [x] W5. Multi-hôte : routage (hôte préféré, places libres, choix affiché), clone automatique de la copie absente,
  retour du travail par le remote git ou par SSH, revue du diff à distance.
- [x] W5b. Comptes OAuth : le poste détient le jeton de renouvellement et distribue des jetons d'accès aux hôtes par le
  pont SSH (W4 copie aujourd'hui le jeton de renouvellement).
- [x] W5c. Suites du multi-hôte : `session.return` appelé à la fin d'une session distante ; sessions distantes dans la
  Vue et le diff distant dans la revue ; places libres d'un hôte = son vrai plafond ; `--host` et route affichée dans le
  TUI ; jeton poussé bien avant l'expiration ; spec web § Hôtes à jour.
- [x] W6. Objectifs et tickets multi-dépôts d'un groupe (une PR par dépôt, liées).

### Distribution et mises à jour (prioritaire, décision du 2026-12-05)

Dépôt public `tomorrow-dev/tomorrow-code` (transféré depuis `Sycatle/tomorrow-code`) à l'historique réécrit ; l'ancien est `Sycatle/tomorrow-code-archive` (privé).
Les numéros d'issues cités dans ce backlog et dans `parity.md` sont ceux de l'archive ; les 16 issues ouvertes sont
recréées en #1 à #16.

- [x] D1. Clé minisign générée sur la machine de release (`crates/tmrw/minisign.pub` rempli) ; `release/release.sh`
  construit et signe `x86_64` et `aarch64` (musl, compilation croisée) et publie les deux. Première release : `v0.1.0-nightly.202612051353`.
- [x] D2. Nightly : la garde complète des 3 h, verte, publie une release `latest` si main a changé ; `stable` à la
  clôture de phase. `release/nightly.sh` et son timer sont en place ; première passe verte : `v0.1.0-nightly.202612051516`.
- [x] D3. `install.sh` (`curl -fsSL … | sh`) : architecture détectée, binaire vérifié par minisign, `tmrw daemon
  install`, linger systemd, mises à jour automatiques activées. `tmrw update` sans token `gh` (dépôt public).
- [x] D4. Mise à jour par le daemon : vérification périodique du canal (`autoUpdatesChannel`, `latest` par défaut),
  téléchargement et signature, bascule au repos entre deux tours, version précédente gardée, retour arrière si la
  nouvelle ne démarre pas ; état dans Système > Maintenance et `tmrw doctor`. Version figée possible.

### Vitrine publique et organisation (décision du 2026-12-05)

- [x] V1. Org `tomorrow-dev` (créée sur le web par Sycatle) ; transfert de `tomorrow-code`, dépôt cité partout
  (`update.rs`, `install.sh`, `release.sh`, `nightly.sh`, docs), description et topics.
- [x] V2. Logo : planche de variantes, choix, SVG clair/sombre, avatar PNG de l'org, bannière des README.
- [x] V3. Docs internes sous `docs/internal/` (chemins de `CLAUDE.md` et des renvois corrigés).
- [x] V4. `tmrw docs reference` : `docs/reference/` (CLI, réglages, hooks, API) générée depuis le code, test anti-dérive.
- [ ] V5. Doc publique anglaise complète : README vitrine (tous modèles et abonnements, VPS recommandé + Tailscale,
  « tomorrow's tool, today »), guide « VPS en 10 minutes » testé sur machine vierge, guides, concepts, FAQ.
  Livré (README vitrine, `docs/guides/`) et le script de l'essai (`release/vps-trial.sh <root@hôte>` : étapes chronométrées, pauses pour les logins et Tailscale, verdict sous 600 s). Reste : le lancer sur une machine vierge.
- [x] V6. Socle communautaire : CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, modèles d'issue et de PR, CHANGELOG,
  Discussions ; profil d'org dans `tomorrow-dev/.github`.
- [x] V7. senior-mode → `tomorrow-dev/tomorrow-skills` : renommage complet (marketplace, plugins, CLI, dossier
  projet), version majeure, note de migration, README anglais seul, description et topics.
- [x] V8. Finitions révélées par la rédaction de la doc (vitrine anglaise, VPS) :
  - `tmrw web pair` donne l'adresse Tailscale quand le port est servi (aujourd'hui `127.0.0.1`, inutile au téléphone) ;
  - le nom Tailscale est relu sans redémarrer le daemon (`Gate::new` le lit une fois : 403 si Tailscale démarre après) ;
  - `install.sh` : redémarre le service quand il existe déjà, et ne promet plus `DISABLE_AUTOUPDATER` depuis le shell ;
  - l'échec de `loginctl enable-linger` est signalé (aujourd'hui ignoré) ;
  - textes français dans une interface anglaise : lignes de Maintenance et `Status::detail`/erreurs de l'updater,
    messages d'appareil non appairé et de lien expiré (`main.tsx`, `data.ts`), manifest (`description`, raccourci
    « Nouvelle session ») ;
  - `/share` ne déclenche plus l'alerte Funnel du port du daemon (`parse_serve` dans `access.rs`) ;
  - `tmrw doctor` n'échoue plus sans login Anthropic quand un autre fournisseur est connecté ;
  - `tmrw uninstall` retire aussi `tmrw.previous` et le service.
- [x] V9. Écarts relevés par la doc (réglages des modèles, login Claude Code, `--enable-auto-mode`, OpenAPI 201,
  `action.yml`, `executors` au schéma). Reste : SDK non publiés (0.0.0, `private`) ; parité à resynchroniser (managed
  settings partiels, login Google natif livré).
- [x] V12. **L'autonomie tient la promesse de la vitrine** (prioritaire avant toute annonce) :
  - le service installé pilote les projets enregistrés, pas le dossier courant (unité sans `WorkingDirectory` : il pilote `~`) ;
  - l'autopilote prend aussi les issues GitHub ; `tickets.source` est câblé (`BacklogFile::locate` reçoit toujours `None`) ;
  - le daemon met à jour sa copie après un merge (sinon l'autopilote attend la case cochée) ;
  - l'exécutant ouvre la PR qu'attend `gh pr merge --squash` (seul `/batch` le demande) ;
  - profil de garde `fast` : une nouvelle dépendance va quand même à une personne (`adds_dependency` n'est vérifié qu'en `safe`) ;
  - `executorModel`/`strongModel` lus par le moteur, montée au modèle fort après deux échecs ;
  - budgets de ticket appliqués aussi au backlog ; critères et tentatives découplés (plus de 3 critères à preuve) ;
  - bouton « Connecter GitHub » (`github: false` en dur), source GitHub persistée, écritures d'issues approuvables
    sur dépôt public (`approve_next`) ;
  - choix d'autonomie du compositeur web lu (`NewSession.autonomy`, `Balanced` en dur) ; question de merge sous
    Livraisons ; entrées d'inbox du moteur avec échéance ;
  - chaînes du daemon vers le web localisées (« Traite le ticket… », leviers, détections).
  Et côté sécurité/coût : jetons lisibles par le Bash sandboxé sans `denyRead` (refus par défaut des fichiers de
  secrets de tmrw), rétention 30 j contre 90 dans l'ADR 0003, doc de `tmrw-store` périmée, `router.mode` hors schéma.
- [x] V16. Suites de V12 : boutons « Approuver »/« Refuser » de l'inbox GitHub en français ; issue sans milestone jamais
  prise ; `tickets.source` hors schéma ; budgets de ticket GitHub non lus par `autonomy.rs` ; écriture approuvée rejouée
  au cycle suivant seulement ; textes du daemon en anglais aussi dans l'interface française (ids traduits par le web) ;
  `review::BASE` figé à `origin/main` ; `docs/internal/specs/2-web.md` à resynchroniser.
- [x] V13. Pipeline des visuels : données de démo (projet, journal), fournisseur scripté rejoué par un endpoint
  compatible local, `media/record.sh` (VHS, Playwright, gifski), sorties sombre et clair dans `docs/assets/media/`.
- [x] V14. Visuels : GIF héros du TUI et captures web bureau et téléphone dans le README et les guides de tomorrow-code ;
  GIF d'un `/frame` puis d'une livraison TDD dans tmrw pour tomorrow-skills.
- [ ] V15. GIF de l'autonomie en action (tickets, agents en parallèle, décision, PR), après V12 et les corrections de A1
  (l'interface change encore).
  Livré : `media/record.sh autonomy` (`autonomy.mjs`, script `discount.json`), non exécuté (build release web lourd, à lancer sur `sya-dev-01`), rien de publié. Reste : l'exécuter, relire le GIF, l'insérer dans le README.
- [x] V10. tomorrow-skills au même standard : doc anglaise complète, catalogue et référence générés (test dans
  `check`), notes internes sous `docs/internal/`, accroche « ship like a senior team ».
- [x] V11. Org : `tomorrow-dev/.github` (README de profil, fichiers communautaires par défaut, Discussions de l'org),
  images de partage 1280×640 des dépôts, dépôts épinglés.

### Lots, par priorité

Fait avant ce découpage : #190 (`stream-json`, budget des sous-agents), #189 (préfixe partagé, clé de cache), #191
(ressources MCP). Les numéros d'issues rattachés restent ouverts jusqu'au lot qui les couvre.

**P0 : la config Claude Code chargée telle quelle**
- [x] 1. Extensions : skills et commandes (#35, #36). (matrice à zéro, 2026-12-06)
- [x] 2. Mémoire et instructions (CLAUDE.md, `@imports`, `rules/`, mémoire auto, #79). (matrice à zéro, 2026-12-06)
- [x] 3. Extensions : MCP (CLI, OAuth, `/mcp`, `@ressources`, prompts, élicitation). (matrice à zéro, 2026-12-06)
- [x] 4. Extensions : plugins (#37) : plugins installés et `--plugin-dir` chargés tels quels (#207), `tmrw plugin`
  (#214, #218). Reste, suivi dans `parity.md` : `/plugin`, `/reload-plugins`, `update`, dépendances,
  `userConfig`, serveurs LSP, output styles.
- [x] 5. Extensions : hooks, le reste (#34). (matrice à zéro, 2026-12-06)
- [x] 6. Contexte et cache (#59, #80, #83, #84, #86, TTL). (matrice à zéro, 2026-12-06)
- [x] 7. Sous-agents et orchestration, T2 et T3 (#61, écarts de #45). (matrice à zéro, 2026-12-06)
- [x] 8. Permissions et sandbox, T2 et T3 (#68 à #75). (matrice à zéro, 2026-12-06)

**P1 : le reste du quotidien**
- [x] 9. Outils (`ToolSearch`, LSP, Bash, Glob indexé, code mode #85, #187, #192). (matrice à zéro, 2026-12-06)
- [x] 10. Sessions et historique, T2 et T3. (matrice à zéro, 2026-12-06)
- [x] 11. TUI, T3 (ligne d'intention, palette, i18n, statusline, 100 000 fichiers) et mise en page du 2026-12-02
  (`docs/internal/decisions.md`, « Mise en page du TUI »). (matrice à zéro, 2026-12-06)
- [x] 11b. Parité TUI → web : les 18 lignes livrées le 2026-12-06 (11b-1 à 11b-5). Restes : édition `e` limitée au texte
  d'Edit/Write, `/branch` à un tour antérieur, `statusLine` d'un projet, sorties `!` non enregistrées, dernier résultat
  des hooks, règles web non appliquées à la session vivante, mémoire auto et dossiers de mémoire des agents. Budget JS
  du premier chargement à 44,79 Ko sur 45 : à regagner avant tout ajout.
- [x] 12. Pilotage et modèles, T2 et T3 (#81, #82). (matrice à zéro, 2026-12-06)
- [x] 13. Entrées et CLI, T1 à T3. (matrice à zéro, 2026-12-06)
- [x] 14. Config, auth et installation ; Headless et SDK ; Observabilité, T1 et T2. (matrice à zéro, 2026-12-06)

**P2 : balayage final**
- [x] 15. Lignes propres à Codex ou au fork, toutes sections (commandes du fork, `--json`, `-o`, `execpolicy`,
  modes sandbox de Codex, login ChatGPT), et le cosmétique de la TUI. (matrice à zéro, 2026-12-06)

Sortie : critères T1 à T3 vérifiés dans le binaire, banc refait, refontes #93, #95, #97, #99 et qualité (#62) bouclées,
matrice T1-T3 à zéro.
État au 2026-12-06 :
- Critères T1 à T3 vérifiés dans le binaire : pas de passe de vérification datée dans le log, à faire.
- Banc refait : non ; dernière base le 2026-12-03 (31c28b38), à rejouer (`bench/perf.sh`) à la clôture.
- Refontes : non ; #13 (tools), #14 (CLI), #15 (store), #16 (provider) et qualité #7 ouvertes, constats encore présents.
- Matrice T1-T3 à zéro : oui (`parity-totals.sh` : 0 de T1 à T6, 1 en T7) ; les 6 lignes « TUI → web » restantes sont faites (2026-12-09).

## Phase 3 : tranche 4

Ouverture : cadrage et élagage.

- [x] Daemon : `tmrw daemon install` (systemd utilisateur), socket Unix, reprise après coupure, `--bg`, `attach`,
  `logs`, `stop`, état publié.
- [x] `tmrw-web` (axum) branché sur le core à la place du faux serveur.
- [x] Objectifs, epics, tickets ; cockpit et digest.
- [x] Inbox : recommandation, questions asynchrones, frontière de l'irréversible, confirmation destructive.
- [x] Budgets (ticket 80 et 100 %, arbre 100 et 120 %) ; plan B OAuth.
- [x] Router : coût espéré journalisé, frontières, sous-agents routés, escalade, advisor, quotas 5 h et 7 j,
  wrap-up 85 et 95 %, Jev.
- [x] Stagnation ; messagerie entre sessions, `/fork`, `/subtask`, file de messages.
- [x] Adaptateur GitHub ; `db`, rétention, purge ; `/fewer-permission-prompts`.
- [x] Fermeture : banc à 50 sessions, critères T4.

## Phase 4 : tranche 5

- [x] Méthode intégrée : cadrage groupé, plan court, registre de critères, une session par PR (vérifié 2026-12-08 : `autonomy::planner`, `autonomy::method`, `tmrw-store/src/mission.rs`, parity l.352 fait ; spec 1 T5 amendée).
- [x] Moteur d'autonomie (décision du 2026-12-03) : graphe de tâches durable dans le daemon, planificateur, exécutant
  neuf par PR, relecteur, superviseur sur événement, concurrence adaptative. (Vérifié 2026-12-09, critère par critère :
  un seul moteur (`tmrw-store/src/graph.rs`, pilote, `/batch`, workflows, routines, `adhoc`) ; planificateur, exécutant
  neuf, relecteur, superviseur sur événement (`SupervisorEvent`, dont `NodeOverBudget` ajouté) ; fiche de 4 Ko
  (`NodeCard`, extracteur sans LLM `from_numbered_sections`) ; modèles par rôle et escalade (`RoleModels`) ; deux
  profils de garde (`fast`) ; concurrence adaptative (`Admission`) ; disque : seuil de démarrage et nettoyage des
  `target` inactifs seulement par règle d'ancienneté, avec trace au journal ; pas de kill en replanification : le plan
  n'ajoute que des nœuds, un nœud interrompu reprend son worktree ; budget par nœud : estimation au découpage
  (`node-budgets.json`), dépassement du double = superviseur ; coût par nœud au cockpit.)
- [x] Tâches planifiées, ponctuelles et récurrentes, et déclencheurs (avancées de la tranche 6) : `CronCreate`,
  `ScheduleWakeup`, `/loop`, `/schedule`, rattrapage au réveil (vérifié 2026-12-08 : parity l.322-334 faites, `tmrw-schedule` verte). Reste : daemon distant (tranche 6, Remote).
- [x] Mission durable, ledger, reset au jalon, `/goal`, boucle `auto` (vérifié 2026-12-08 : parity l.331, 332, 344, 345 faites).
- [x] Preuves, DoD, reviewer froid, merge autonome au vert (vérifié 2026-12-08 : parity l.311, 346, 438 faites ; `daemon/autonomy.rs` garde, relecteur, `merge_queue.rs`, `066b9ecf`). Reste : la proposition « fusion seule après 10 livraisons » (D4a) est cadrée dans `a-trancher.md` (défaut `fast` contre D4a à trancher), pas construite, le profil `guardProfile` fusionne déjà seul au vert.
- [x] Pool de worktrees chauds, conflits notifiés, isolation en worktree, hooks `WorktreeCreate` (vérifié 2026-12-08 : parity l.298, 305, 396 faites, `tmrw-worktree` verte, Système sert l'état du pool et `CleanWorktrees`).
- [x] `/batch`, workflows, `/code-review`, `/security-review`, `ReportFindings` (vérifié 2026-12-09 : parity l.142, 148, 281, 304, 306, 415, 416, 421 faites ; skills `batch`, `code-review`, `security-review` embarqués, `tmrw batch`, `tmrw workflow`, outil `ReportFindings` ; `ultra` hors périmètre).
- [x] Backlog piloté, post-mortem, estimation et best-of-N, méthode de plugin `tomorrow.*` (vérifié 2026-12-09 : parity l.349-357 et 438 faites ; `tmrw-core` `postmortem.rs`, `best_of_n.rs`, `autonomy/estimate.rs`, `autonomy/method.rs`).

## Phase 5 : tranche 6

Élagage fait le 2026-12-02 : Remote Control, `/ultrareview` cloud, créneaux de quota, attache distante.

- [x] ACP dans les deux sens (agent pour Zed, Claude Code et Codex comme exécutants) (vérifié 2026-12-08 : parity l.627-628 faites ; `crates/tmrw/src/acp/{agent,client}`, `tmrw-core/src/executor.rs`, faux client de test).
- [x] Canaux : adaptateurs JSON lignes, webhook sortant, `--channels` (vérifié 2026-12-08 : `daemon/channels.rs`, `daemon/telegram.rs`, `options.rs` `--channels`, parity l.629-630 faites). Les adaptateurs sont des serveurs MCP de canal (`channels.servers`), pas du JSON lignes brut : à confirmer, voir `docs/internal/a-trancher.md` si présent.
- [x] Remote : `remote add` par SSH, `attach`, `teleport`, workers distants (vérifié 2026-12-08 : parity l.622-624 ; `remote.rs`, `bootstrap.rs`, `teleport.rs`, `daemon/federation.rs` envoie un nœud de PR à un hôte). Reste : le critère T6.4 sur build-host, hors périmètre (décision du 2026-12-04) ; un essai de bout en bout sur un hôte réel est impossible tant que `sya-dev-01` est injoignable (voir a-trancher.md).
- [x] Routines : surveillance de PR (vérifié 2026-12-08 : skills `/steward --tend` et `/ship`, `daemon/routines.rs`, `daemon/pr_set.rs`, parity l.333 faite).
- [x] `mcp serve`, `codex apply` (vérifié 2026-12-08 : `mcp_serve.rs`, `apply.rs`, parity l.171 et l.462 faites).

## Phase 6 : tranche 7 et bascule

- [x] Client web léger et Tailscale, coque desktop Linux (vérifié 2026-12-09 : `tmrw-web`, `desktop.rs`, `daemon/access.rs`, parity « Distant et multi-appareils » faite ; `cargo check -p tmrw-web -p tmrw --all-targets` vert). Reste : essai réel sur machine vierge (V5), voir `release/vps-trial.sh`.
- [x] API HTTP, SDK, Agent SDK TS et Python (vérifié 2026-12-08 : `tmrw api openapi | diff - sdk/openapi.json` vide, `pnpm typecheck` du SDK TS vert, 3 tests Python verts, parity l.485 faite, Agent SDK 0.3.336 vérifié). Reste : publication des SDK (0.0.0, `private`), voir `docs/internal/a-trancher.md`.
- [ ] Intégrations retenues (vérifié 2026-12-09 : GitHub Actions, `tmrw github`/`pr`, OTel, dictée, agent teams faits, tests ajoutés ; reste l'essai réel de VS Code, voir `a-trancher.md` B1) : VS Code, GitHub Actions et `tmrw github`/`pr`, OTel, dictée, agent teams,
  navigateur par MCP, `Artifact`, export et partage, `update`, évals de skills et de plugins, `/insights`.
- [ ] Matrice à 100 % : bascule proposée dans l'inbox.

## Fait

- 2026-11-30 :
  - TUI quotidienne (#109, #111, #113, #123, #126, #127, #133, #135, #139, #140, #145) ;
  - ADR 0018 lots 1 à 6 (#112, #130, #134, #141 à #144, #146) ;
  - ADR 0019 (#116, #119, #121) ;
  - refontes ADR 0017 de config, context, sandbox, policy et mcp (#100 à #104) ;
  - relectures de sécurité et de revue (#136, #137).
- Audit ADR 0017 par crate : issues #89 à #99. Isolation des sessions et historique partagé (#88, #96).
