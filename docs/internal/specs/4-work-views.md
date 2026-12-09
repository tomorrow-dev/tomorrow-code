# Vues du travail : Liste, Tableau, Frise

Remplace et étend la § 5.12 bis de `2-web.md` (Kanban et Roadmap). Décision : `decisions.md`, « Vues du travail, le simple d'abord (2026-12-09) ».

## 0. Principe directeur (prime sur tout le reste)

Le plus simple et intuitif possible. On transforme la gestion en trois questions : **qu'est-ce qui attend ma décision ? qu'est-ce qui avance ? qu'est-ce qui est fini ?**

1. **Divulgation progressive.** L'écran par défaut montre une seule vue, trois états (À faire, En cours, Fini) et, en tête, « Ce qui attend ta décision ». Tout le reste (WIP, couloirs, champs, vues enregistrées, tableaux de bord, chemin critique) est derrière **Avancé**, la palette (Cmd-K) ou une phrase à « Dis-moi ».
2. **Zéro configuration.** Le pilote déduit priorité, santé, WIP et ordre. Rien à régler pour que ça marche.
3. **Plafond de contrôles visibles :** 5 sur mobile, 8 sur bureau (vérifié en e2e, § 11). Une action principale évidente : « + Ajouter ».
4. **Vocabulaire de tous les jours :** à faire, en cours, à toi, fini, bloqué, plus tard. Jamais « epic », « sprint », « story points », « WIP », « swimlane » à l'écran par défaut ; sous Avancé, le mot simple d'abord (« limite en cours (WIP) »).
5. **Tout se dit** à « Dis-moi » (§ 8).
6. **On supprime plutôt qu'on ajoute :** chaque emprunt à GitHub Projects, Linear ou Jira passe le test « une personne non technique la comprend en 5 s sans aide », sinon il est caché ou retiré (tableau § 12).

## 1. Modèle de données (rétrocompatible)

Fichiers inchangés : `.tmrw/backlog/<id>-<slug>.md` (`Item`), `.tmrw/roadmap/<id>.md` (`Milestone`), crate `tmrw-work::tracked`. Tout ajout est **optionnel** : un fichier sans le champ se lit comme avant, un champ inconnu est conservé à la réécriture (`Frontmatter` garde l'ordre et les clés).

### 1.1 Statuts : 6 en stock, 3 à l'écran

| Statut fichier | Affiché | Colonne |
|---|---|---|
| `proposed` | « Proposé » | aucune : bloc « Ce qui attend ta décision » (triage) |
| `todo` | À faire | À faire |
| `doing` | En cours | En cours |
| `blocked` | En cours + pastille « Bloqué » (rouge) | En cours |
| `test` | En cours + pastille « À toi » (à tester) ; aussi dans « Ce qui attend ta décision » | En cours |
| `done` | Fini | Fini |

Aucun statut n'est ajouté ; le format ne change pas.

### 1.2 Hiérarchie

`objectif › jalon › élément › sous-élément`.

- **Objectif** : nouveau champ optionnel `goal: <id d'objectif>` sur le jalon (les objectifs existent déjà côté daemon). Absent : le jalon est « sans objectif ».
- **Jalon** : `Milestone` existant (`horizon`, `appetite`, `due`, `pilot`) + champs optionnels `start: YYYY-MM-DD`, `after: [<jalon>…]`.
- **Élément** : `Item` existant (`milestone`, `rank`, `after`).
- **Sous-élément** : nouveau champ optionnel `parent: <id d'élément>` ; un sous-élément est un élément normal (même fichier, même statut). Un seul niveau : un `parent` qui a lui-même un `parent` est signalé par `check` (`ProblemKind::NestedParent`).
- **Dépendances** : `after` (déjà présent sur `Item`) ; `check` signale un cycle (`ProblemKind::Cycle`).

### 1.3 Champs optionnels de l'élément (façon GitHub, dans le frontmatter)

| Clé | Type | Défaut si absent (déduit) |
|---|---|---|
| `priority` | `urgent` \| `high` \| `normal` \| `low` | déduit par le pilote : chemin critique → `high`, bloque un autre → `high`, sinon `normal` |
| `estimate` | entier, jours (0,5 accepté : `0.5`) | médiane du délai de cycle du projet (§ 7) |
| `labels` | liste de chaînes | vide |
| `iteration` | `YYYY-Www` (semaine ISO) | semaine où l'élément est passé `doing` |
| `parent` | id | aucun |
| `lane` | chaîne libre | aucun (couloirs regroupent alors par jalon) |
| `field.<nom>` | chaîne | champ personnalisé libre, filtrable ; jamais montré hors Avancé |

Le daemon expose la valeur **effective** et sa provenance (`set` ou `inferred`) : l'interface affiche une valeur déduite en gris, sans réglage.

### 1.4 Limite en cours (WIP)

- Défaut déduit, aucun fichier : `wip = max(1, agents parallèles du pilote)` par projet.
- Surcharge optionnelle (Avancé) : `.tmrw/views/board.json` → `{ "wip": { "doing": 3 }, "lanes": "milestone" }`.
- **Le pilote respecte la limite** : il ne passe pas un élément `todo → doing` si le compte `doing + blocked` du projet atteint la limite ; il le dit dans le battement (« J'attends qu'un élément se termine pour en commencer un autre »). La personne peut dépasser à la main (avertissement non bloquant).

### 1.5 Vues enregistrées

`.tmrw/views/<slug>.json`, une par vue, par projet (dossier créé à la première vue enregistrée seulement) :

```json
{ "name": "Urgent de la semaine", "layout": "list|board|timeline",
  "filter": "priority:urgent iteration:@this",
  "group": "status|milestone|lane|priority|label|none",
  "sort": "rank|priority|due|updated", "chart": null }
```

`chart` (tableau de bord, § 9) : `{ "kind": "burnup|velocity|cycle|count", "by": "week|status|label" }`. Trois vues **intégrées**, non écrites sur disque, non supprimables : Liste, Tableau, Frise. Le filtre est la syntaxe de § 6.

## 2. Écran par défaut

Une seule route `/travail` (les anciennes `/kanban` et `/roadmap` redirigent vers `?v=board` et `?v=timeline`). Mobile : Liste par défaut. Bureau : Tableau par défaut. Le dernier choix est retenu (stockage local, pas de fichier).

### 2.1 Mobile (375 px), 5 contrôles

```
┌───────────────────────────────┐
│ Dis-moi…                  🎤  │ 1 barre (champ + micro = 1 contrôle composé)
├───────────────────────────────┤
│ Ce qui attend ta décision (2) │
│ ┌ Ajouter l'export CSV ?    ┐ │ carte : glisser → accepter, ← plus tard
│ └ [Oui]   [Plus tard]       ┘ │ (boutons dans la carte, comptés comme contenu)
├───────────────────────────────┤
│ [ Liste ▾ ]          [Avancé] │ 2 sélecteur de vue  3 Avancé
├───────────────────────────────┤
│ En cours · 2                  │
│ ● Connexion Google      agent │ toucher → détail ; appui long → déplacer
│ ● Page tarifs  À toi          │
│ À faire · 5                   │
│ ○ Export CSV                  │
│ Fini · 12  (replié)           │
├───────────────────────────────┤
│                   [ + Ajouter ]│ 4 action principale (bouton flottant 56 px)
└───────────────────────────────┘
  5 = sélecteur de projet dans l'en-tête de l'app (déjà là)
```

Cibles ≥ 44 px. Pas de défilement horizontal de la page. Les cartes de décision et les lignes d'éléments sont du contenu, pas des contrôles (§ 11).

### 2.2 Bureau (1440 px), Tableau, 8 contrôles

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ Dis-moi…                                                   🎤 │ 1            │
├──────────────────────────────────────────────────────────────────────────────┤
│ Ce qui attend ta décision (3)  Export CSV ? [Oui][Plus tard]  … tout voir →  │
├──────────────────────────────────────────────────────────────────────────────┤
│ [Liste|Tableau|Frise] 2   Filtrer… 3        [Avancé] 4      [+ Ajouter] 5    │
├────────────────────────┬────────────────────────┬────────────────────────────┤
│ À faire · 5            │ En cours · 2           │ Fini · 12                  │
│ ┌────────────────────┐ │ ┌────────────────────┐ │ ┌────────────────────────┐ │
│ │ Export CSV         │ │ │ Connexion Google   │ │ │ Page d'accueil   ✓     │ │
│ │ Bêta · urgent      │ │ │ agent · 2/3 ✓      │ │ └────────────────────────┘ │
│ └────────────────────┘ │ │ Page tarifs À toi  │ │ (7 derniers jours, puis    │
│                        │ └────────────────────┘ │  « voir tout »)            │
└────────────────────────┴────────────────────────┴────────────────────────────┘
 6 projet (en-tête app)  7 palette (Cmd-K, icône)  8 aide clavier (?)
```

Colonne de lecture des détails : panneau latéral de 720 px max (proposition 5 des maquettes).

## 3. Les trois vues

### 3.1 Liste (backlog ordonné, façon Jira)

Groupes repliables À faire / En cours / Fini, ordre = `rank`. Une ligne : pastille d'état, titre, jalon en méta (11,5), « agent » ou « À toi ». Sous-éléments indentés sous leur parent, repliés (« 2/3 »). Glisser (pointeur) ou appui long (toucher) réordonne (`backlog_move`). Bureau : colonnes supplémentaires (priorité, estimation) **seulement** si une vue Avancé les demande.

### 3.2 Tableau (colonnes de statut)

Trois colonnes (§ 1.1). Glisser entre colonnes change le statut, dans une colonne réordonne ; toast « Annuler » 8 s (comportement actuel conservé). Mobile : une colonne à la fois, onglets « À faire · En cours · Fini » en accroche horizontale (pas de débordement). Avancé : **couloirs** (par jalon, couloir `lane`, priorité ou étiquette), compteur « 3/3 » sur En cours quand une limite WIP est atteinte (ambre, jamais bloquant).

### 3.3 Frise (Roadmap)

Défaut : jalons seulement, une barre par jalon sur le temps, colonnes Maintenant / Ensuite / Plus tard en fond quand aucune date n'existe (proposition 4).

```
Bureau                          déc.        janv.          févr.
                                  │ aujourd'hui
Bêta publique   ████████████░░░░░░┃░░░░░┤ 12 janv.   ● vert
  └→ Paiements               ░░░░░┃░░░░░░░░░░░░┤          ● ambre
Mobile                            ┃      ░░░░░░░░░░░░░░░░┤  (Plus tard)
[Semaine|Mois|Trimestre]  (zoom, Avancé sur mobile)
```

- **Barre :** de `start` (sinon date du premier `doing`, sinon aujourd'hui) à `due` (sinon `start + appetite`, sinon fin de colonne d'horizon). Remplissage = part finie (neutre), couleur de bord = santé (§ 7).
- **Aujourd'hui :** trait vertical accent, libellé « aujourd'hui ».
- **Dépendances :** flèche coudée de la fin du prédécesseur au début du successeur (`after` des jalons, et `after` des éléments quand un jalon est déplié). Une flèche qui remonte le temps (successeur commence avant la fin du prédécesseur) est rouge.
- **Chemin critique (Avancé ou « Dis-moi : chemin critique ») :** plus long chemin du graphe `after` pondéré par l'`estimate` effective des éléments non finis ; ses barres et flèches sont en trait plein épais, le reste estompé.
- **Zoom :** Semaine / Mois / Trimestre (défaut Mois) ; Ctrl-molette et pincement.
- **Déplier un jalon :** ses éléments en sous-barres (ordre `rank`).
- **Mobile :** liste verticale des jalons, une mini-barre de progression et la date ; la vraie frise horizontale est derrière Avancé (défilement interne, jamais la page).
- SVG en chargement paresseux (budget § 10).

## 4. Navigation et clavier (bureau)

| Touche | Action |
|---|---|
| `C` | créer (focus « Dis-moi » en mode ajout) |
| `J` / `K` | élément suivant / précédent |
| `Entrée` | ouvrir le détail ; `Échap` fermer |
| `1` `2` `3` | passer À faire / En cours / Fini |
| `Maj+J` / `Maj+K` | descendre / monter dans l'ordre |
| `X` | sélectionner (lot) |
| `V` | changer de vue (Liste → Tableau → Frise) |
| `/` | filtrer |
| `Cmd/Ctrl-K` | palette |
| `?` | aide clavier |
| `A` / `L` / `R` / `M` | triage : accepter / plus tard / rejeter / fusionner (sur un Proposé) |

Aucun raccourci quand le focus est dans un champ. Focus visible, ordre de tabulation = ordre visuel.

## 5. Palette de commandes (Cmd-K)

Une liste filtrée au fil de la frappe, en chargement paresseux. Entrées : aller à une vue (intégrée ou enregistrée), créer un élément, changer l'état de l'élément courant, filtrer (`priorité urgente`, `étiquette …`), enregistrer la vue, afficher le chemin critique, ouvrir le tableau de bord, régler la limite en cours, choisir les couloirs. **C'est la porte de toutes les fonctions Avancé** ; une phrase non reconnue est envoyée à « Dis-moi ».

## 6. Filtres

Syntaxe texte unique, partagée par la barre filtre, les vues enregistrées et « Dis-moi » : `clé:valeur` séparés par des espaces (ET), virgule = OU. Clés : `status`, `milestone`, `goal`, `priority`, `label`, `iteration` (`@this`, `@last`), `who` (`agent`|`me`), `field.<nom>`, texte libre = titre. Alias français acceptés (`état:`, `jalon:`, `priorité:`, `étiquette:`, `qui:moi`). L'interface par défaut n'affiche qu'un champ « Filtrer… » ; pas de constructeur de filtres.

## 7. Suivi : santé, burn-up, vélocité, délai de cycle

Source : `productivity.jsonl` (début et livraison de chaque élément) + fichiers du backlog.

- **Vélocité** `v` = éléments finis par semaine, moyenne des 4 dernières semaines pleines (projet, ou jalon s'il en a ≥ 3).
- **Délai de cycle** = `livré − début` par élément ; on montre la médiane et le 85e centile sur 30 jours.
- **Burn-up** (par jalon) : deux courbes par jour, `fini(t)` et `total(t)` (périmètre, éléments rattachés au jalon à la date t, depuis l'historique git des fichiers ou, à défaut, constant).
- **Fin prévue** = `aujourd'hui + reste / v` semaines (reste = éléments non finis, ou somme d'`estimate` si toutes connues).
- **Santé** du jalon :
  - **vert** : pas d'échéance, ou fin prévue ≤ `due` et aucun élément bloqué depuis > 2 jours ;
  - **ambre** : fin prévue entre `due` et `due + 20 %` de la durée du jalon, ou un élément bloqué > 2 jours, ou appétit dépassé (`AppetiteConflict`) ;
  - **rouge** : fin prévue > `due + 20 %`, ou `due` passée avec du reste, ou v = 0 depuis 2 semaines avec du reste.
- Le pilote écrit la santé et **2 lignes** (constat, prochaine action) à chaque battement et dans le résumé du soir, dans `.tmrw/roadmap/<id>.md` sous les champs `health: green|amber|red` et `health_note: "…"` (optionnels, réécrits par le pilote seulement).
- Écran par défaut : une pastille de couleur sur le jalon et ses 2 lignes au survol / toucher. Les courbes sont sous Avancé.

## 8. « Dis-moi » (ajouts à la grammaire existante)

Tout ce qui est faisable à la souris l'est en phrase : « mets X en cours », « X est fini », « X après Y », « X sous Y » (parent), « X urgent », « étiquette front sur X », « montre le tableau / la liste / la frise », « filtre urgent », « enregistre cette vue sous Urgent », « chemin critique », « comment va la bêta ? » (santé + 2 lignes), « accepte tout », « fusionne X dans Y ». Même règle d'annulation (toast 8 s, aperçu pour les lots et suppressions).

## 9. Triage et tableau de bord

**Triage (façon Linear), bloc « Ce qui attend ta décision » :** les `proposed`, puis les `test` (« À tester »), puis les conflits de priorité et d'appétit existants. Quatre gestes : **Oui** (→ `todo`), **Plus tard** (→ `todo`, rang en fin, horizon `later` du jalon s'il n'en a pas), **Non** (→ corbeille `.tmrw/trash/`, annulable), **Fusionner** (sous « … » : choisit un doublon, concatène critères et liens dans la cible, met la source à la corbeille). Doublon suggéré quand deux titres partagent ≥ 60 % de mots normalisés. Mobile : glisser à droite = Oui, à gauche = Plus tard.

**Tableau de bord par filtre (Avancé) :** une vue enregistrée avec `chart` non nul affiche un graphique (burn-up, vélocité, délai de cycle, comptage groupé) sur les éléments du filtre ; `/travail?v=<slug>`. Un chiffre en grand puis le graphique (proposition 6). Graphiques en SVG paresseux, couleurs réservées aux états (proposition 3).

## 10. API et commandes

Lecture (étend `GET /api/backlog?p=`, champs optionnels ajoutés aux types `tmrw-web-types`, ts-rs régénère `web/app/src/gen`) :

- `BacklogItem` + `parent`, `priority`, `estimate`, `labels`, `iteration`, `lane`, `fields: Record<string,string>`, `inferred: string[]` (clés dont la valeur est déduite).
- `BacklogMilestone` + `goal`, `start`, `after`, `health`, `healthNote`, `forecast` (date).
- `Backlog` + `wip: Record<project, {limit, inferred}>`, `views: SavedView[]`.
- `GET /api/backlog/metrics?p=&milestone=&filter=` → `{ burnup: [{day, done, total}], velocity: [{week, done}], cycle: {median, p85}, forecast }` (paresseux, pas dans la lecture principale).

Commandes (`Command` web, variantes à ajouter, reflétées dans `web/app/src/core/bindings.ts`, vérifiées par `web_bindings.rs`) :

| Commande | Effet |
|---|---|
| `BacklogSetFields { project, id, set: Record, unset: [] }` | priorité, estimation, étiquettes, itération, lane, `field.*`, parent |
| `BacklogSetAfter { project, id, after: [] }` | dépendances (refuse un cycle) |
| `BacklogTriage { project, id, verdict: accept\|later\|reject }` | triage |
| `BacklogMerge { project, from, into }` | fusion de doublon |
| `MilestoneSet { project, id, start?, due?, after?, goal? }` | dates et dépendances du jalon (la frise devient éditable par glisser) |
| `ViewSave { project, view }` / `ViewRemove { project, slug }` | `.tmrw/views/<slug>.json` |
| `BoardSet { project, wip?, lanes? }` | `.tmrw/views/board.json` |

CLI/TUI (même lot) : `tmrw backlog set <id> key=value…`, `tmrw backlog triage <id> accept|later|reject`, `tmrw backlog merge <from> <into>`, `tmrw backlog health [<jalon>]` ; `/roadmap` affiche la santé. `tmrw api openapi` régénéré.

Budgets : JS initial ≤ 60 Ko brotli, CSS ≤ 14 Ko brotli ; Frise, palette, graphiques et Avancé en `lazy()`.

## 11. Budget de simplicité (vérifiable)

- **Contrôle visible** = élément interactif (`button`, `a`, `input`, `select`, `[role=button|tab|switch|combobox]`, `[tabindex="0"]`) visible dans le viewport initial, **hors** les cartes et lignes de contenu (marquées `data-content`) et hors l'en-tête global de l'app (marqué `data-chrome`, compté à part : ≤ 3 sur mobile).
- Plafonds : **≤ 5 sur mobile (375 × 812), ≤ 8 sur bureau (1440 × 900)**, pour chaque vue intégrée, écran par défaut, Avancé fermé.
- Test : `pnpm -C web/app e2e:controls` (nouveau, Chrome sans tête, faux daemon `default`), échoue au-delà ; il tourne aussi sur les pages déjà existantes de la nav « Pilote ».
- **Parcours en 3 gestes max** (mesurés en e2e, un geste = clic, touche, glisser ou phrase validée) :
  - créer : `+ Ajouter` → titre → Entrée (ou `C`, titre, Entrée ; ou une phrase à Dis-moi) ;
  - déplacer : glisser la carte (1) ; ou ouvrir → choisir l'état (2) ;
  - finir : glisser vers Fini (1) ; ou « X est fini » (1).
- Aucun texte de l'écran par défaut ne contient : epic, sprint, story, point, WIP, swimlane, backlog, triage, velocity (test sur le DOM, liste dans `strings.ts`).

## 12. Ce qui est caché derrière Avancé (ou palette, ou Dis-moi)

| Fonction | Inspiration | Défaut visible ? |
|---|---|---|
| 3 états, ordre, « Ce qui attend ta décision », Liste/Tableau/Frise, santé (pastille) | — | oui |
| Limite en cours (WIP) | Jira | non (déduite, le pilote la respecte) |
| Couloirs | Jira | non |
| Champs : priorité, estimation, étiquettes, itération, personnalisés | GitHub Projects | non (priorité déduite affichée en méta seulement si `urgent`) |
| Regroupement, tri, vues enregistrées | GitHub Projects | non |
| Tableaux de bord, burn-up, vélocité, délai de cycle | Jira | non |
| Chemin critique, zoom de la frise, frise horizontale mobile | Jira | non |
| Fusionner un doublon | Linear | sous « … » de la carte |
| Sous-éléments | Jira/Linear | compteur « 2/3 » visible, création sous Avancé ou « X sous Y » |
| Itérations comme écran de planification | Jira (sprint) | **retiré** (échoue au test des 5 s ; le champ reste filtrable) |
| Story points | Jira | **retiré** (l'estimation est en jours) |

## 13. Chantiers (5, indépendants, dans cet ordre)

Chaque chantier : un commit par élément, `cargo check` des crates touchées, `pnpm -C web/app check`, e2e overflow/errors/real verts, budgets tenus, TUI et web dans le même lot.

**C1. Modèle et API (fondation) — FAIT (données, commandes, routes, limite WIP du pilote ; reste : `sdk/openapi.json` si les routes changent).** `tmrw-work::tracked` : champs § 1.2-1.3 (optionnels, conservés), `check` (cycle, parent imbriqué), valeurs déduites avec provenance, `.tmrw/views/` (lecture/écriture), commandes § 10, CLI.
Acceptation : un fichier de l'ancien format se lit et se réécrit à l'octet près ; un champ inconnu survit à une réécriture ; un cycle `after` est refusé par `BacklogSetAfter` et signalé par `check` ; `web_bindings` vert ; `sdk/openapi.json` à jour.

**C2. Écran unique simple (Liste + Tableau + décision).** Route `/travail`, redirections, 3 états, bloc « Ce qui attend ta décision » avec triage (Oui / Plus tard / Non / Fusionner), mobile d'abord, test `e2e:controls`.
Acceptation : ≤ 5 / ≤ 8 contrôles (§ 11) ; créer, déplacer, finir en ≤ 3 gestes (e2e) ; aucun mot interdit ; cibles ≥ 44 px ; overflow et console propres ; JS ≤ 60 Ko, CSS ≤ 14 Ko brotli.

**C3. Clavier et palette.** Raccourcis § 4, palette § 5 (paresseuse), aide `?`, grammaire « Dis-moi » § 8.
Acceptation : chaque raccourci a un test ; toute fonction Avancé est atteignable depuis la palette ; chaque phrase de § 8 a un cas dans `tell.test.ts` ; aucune touche n'agit dans un champ.

**C4. Frise.** § 3.3 : barres, aujourd'hui, flèches, zoom, déplier, chemin critique, glisser les dates (`MilestoneSet`), mobile vertical.
Acceptation : un graphe de test donne le chemin critique attendu (test Rust du calcul) ; flèche rouge si la dépendance remonte le temps ; aucun débordement à 375 px ; chargement paresseux (absent du paquet initial).

**C5. Suivi et Avancé.** Santé § 7 écrite par le pilote (battement + résumé du soir), respect de la limite WIP par le pilote, `/api/backlog/metrics`, burn-up / vélocité / délai de cycle, vues enregistrées et tableaux de bord, couloirs.
Acceptation : formules testées sur un `productivity.jsonl` fixe (vélocité, médiane, p85, fin prévue, couleur) ; le pilote ne démarre pas un élément quand la limite est atteinte (test d'engine) ; santé + 2 lignes présentes dans le résumé du soir ; une vue enregistrée se relit après redémarrage ; Avancé fermé, le budget de simplicité de C2 tient toujours.

**C5, volet rapports : fait (2026-12-09).** Santé écrite par le pilote (battement, résumé du soir, pastille de la frise), `/api/backlog/metrics`, burn-up, vélocité, délai de cycle, prévision, `tmrw backlog health`, tableau de bord par filtre et vues enregistrées derrière Avancé (SVG, chargement paresseux). Reste : limite WIP, couloirs, et les types de champs du chantier données (`health`, `start`, `after`) à relire une fois sur `main`.

Ordre : C1 d'abord (types partagés) ; C2, C3, C4 en parallèle ensuite ; C5 en dernier (dépend des métriques et du pilote). C2 seul suffit à livrer la valeur pour une personne non technique.
