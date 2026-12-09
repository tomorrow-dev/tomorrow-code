# Autonomie : l'écran qui rend le moteur lisible

Piste de maquettes (design seulement, aucun code produit) pour la route `/autonomie` et la commande `/autonomy`. Chaque écran existe en anglais (`x.html`) et en français (`x.fr.html`), sombre et clair, avec une fiche `.md`, des captures 1440 px et 390 px dans `captures/` (largeurs de bureau vérifiées à 1280, 1440 et 1920 : la colonne est plafonnée à 1 120 px). Jetons : `web/app/src/styles.css`. Préfixe CSS `au-`. Mots : `../glossary.md`.

| Écran | Fiche | Contenu |
|---|---|---|
| Autonomie (`/autonomie`) | `overview.md` | phrase d'état, bouton Pause/Reprendre, pourquoi ça ne bouge pas, pipeline, réglages avec source, historique, détail technique replié ; états tout va bien, bloqué, question, en pause, contradiction, vide, erreur, texte long |
| Élément | `item.md` | où il en est, travail et travaux liés en arbre (un clic ouvre la session), preuves, suite |
| Niveau | `level.md` | le composant unique : trois cartes, ce que chacune change ici |
| Terminal (`/autonomy`) | `tui.md` | le même écran à 100 et 60 colonnes |

## Ce que l'écran remplace

Aujourd'hui l'autonomie se lit à quatre endroits qui ne disent pas la même chose : les pages **Goals** (`/objectifs`, `/objectif`) et **Tickets** (`/tickets`) de l'ancien modèle d'objectifs, la page **Travail** du backlog (`.tmrw/backlog`), et des **notices du pilote** éparpillées (sessions refusées, niveau affiché, file bloquée) qui n'apparaissent que dans des journaux. Résultat constaté sur le VPS : un pilote qui ne produit rien (le travail d'arrière-plan est refusé : « Permission denied: Write needs approval, headless mode cannot ask »), un niveau affiché qui n'était pas celui appliqué, deux systèmes parallèles, des sessions invisibles.

- **Autonomie remplace Goals et Tickets.** `/objectifs`, `/objectif` et `/tickets` redirigent vers `/autonomie`. Le but d'un projet reste une phrase en tête de projet ; les jalons restent dans Travail.
- **Un seul pipeline.** Les éléments de Travail (le backlog) SONT les lignes du pipeline : mêmes éléments, mêmes six étapes (À faire, Questions, En préparation, Vérification, À valider, Livré). Travail garde ses vues liste, tableau et frise ; leurs statuts viennent des mêmes données. Plus de second système.
- **Les notices du pilote deviennent des diagnostics** de « Pourquoi ça ne bouge pas ? », chacun avec le bouton qui corrige. Elles ne sont plus émises seulement en journal.
- **Le niveau n'est affiché qu'à un endroit**, avec la source de ce qui est réellement appliqué.

## Données à exposer par le daemon

Une seule ressource, calculée côté daemon (pas recomposée par chaque client), pour que web, terminal, push et Telegram disent exactement la même phrase : `GET /api/v1/projects/{id}/autonomy`, plus l'événement `autonomy.changed` sur le flux existant. Commandes : `pause`, `resume`, `set_level`, `fix_diagnostic`, `undo_decision`.

| Bloc | Champs |
|---|---|
| `engine` | `state` : `running`, `waiting_user`, `blocked`, `paused`, `idle_empty`, `offline` ; `since` ; `agents_working` ; `queued` ; `next_item` ; `last_delivery_at` ; `sentence` et `lead` (phrases prêtes, EN et FR) |
| `pause` | `paused`, `by` (`user` ou `engine`), `at`, `agents_stopped_cleanly` |
| `counts` | par étape : `todo`, `questions`, `building`, `checking`, `to_approve`, `delivered` ; par statut : `run`, `blocked`, `waiting_user`, `queued`, `paused`, `auto_merge`, `done` |
| `items[]` | `id`, `title`, `stage`, `status`, `stage_entered_at`, `agent` (`model`, `effort`), `cost_cents`, `session_id`, `children[]` (`id`, `title`, `status`, `agent`, `started_at`, `cost_cents`), `proofs[]` (`name`, `status`, `detail`), `blocker` (id d'un diagnostic), `history[]` |
| `settings[]` | `key` (`level`, `permissions`, `merge`, `concurrency`, `guard`), `label`, `value_text` (phrase), `value_raw` (pour le détail technique), `source` : `project`, `level`, `account`, `default`, `legacy` ; `source_detail` (fichier et clé, détail technique seulement) ; `applied` (booléen) ; `overridden_by` ; `chosen` (valeur choisie si différente de l'appliquée) |
| `diagnostics[]` | `id`, `kind`, `severity` (`blocks`, `slows`, `waits`), `since`, `sentence`, `detail`, `raw_message` (le texte brut du moteur), `fix` (`id`, `label`, `kind`) |
| `history` | `deliveries[]` (`item`, `at`, `checks`, `merged_by`), `decisions[]` (`text`, `at`, `undo_until`, `undo_id`) |
| `tech` | `log` (queue du journal du moteur), `graph` (`nodes[]`, `edges[]` du graphe de tâches) |

Types de diagnostic à couvrir (un par cause connue, chacun avec son correctif) :

| `kind` | Phrase | Correctif |
|---|---|---|
| `headless_permission_denied` | L'assistant ne peut pas écrire : permission refusée. | Autoriser (met le profil de permissions des sessions d'arrière-plan au niveau appliqué, borné au dossier de travail) |
| `question_pending` | Une question t'attend. | Répondre (ouvre la question) |
| `no_remote` | Pas de dépôt distant : la livraison reste sur cet ordinateur. | Créer un dépôt |
| `quota_low` | Presque plus de quota : reprise à 14 h. | Changer de compte |
| `git_identity_missing` | Ton nom et ton e-mail manquent pour signer les livraisons. | Régler |
| `legacy_setting_conflict` | Un ancien réglage l'emporte sur ton niveau. | Corriger (retire l'ancien réglage) |
| `engine_unreachable` | Je n'arrive pas à joindre le moteur. | Réessayer |
| `waiting_first_delivery` | (information) 1 élément à la fois jusqu'à la première livraison. | aucun |

Règles : la `source` de chaque réglage est celle réellement appliquée (jamais celle choisie) ; si les deux diffèrent, `chosen` est rempli et un diagnostic `legacy_setting_conflict` existe ; tout moteur qui n'a lancé aucun agent depuis plus de 60 secondes alors que des éléments attendent émet au moins un diagnostic ; les diagnostics sont classés `blocks`, puis `slows`, puis `waits`.

## Écarts avec le glossaire

Le glossaire interdit « cadrage » et « pilote automatique » : l'étape s'appelle donc **Questions** et le niveau **Autonome** (Hands-off), comme dans `session-reglages/permissions.md`. « Session » ne s'affiche pas : on dit « travail » et « travaux liés ». À ajouter au glossaire : Autonomie / Autonomy, Concurrence / Concurrency, Garde / Guard, Preuves / Proofs, Travail lié / Linked task, Réglages en vigueur / Settings in force. `index.html` et le `README.md` de `v2/` n'ont pas été modifiés (hors périmètre) : à compléter avec les quatre écrans.

## Critères de réussite

1. **Cinq secondes.** Une personne qui ouvre `/autonomie` dit, sans scroller ni cliquer, si le moteur travaille ou pourquoi il ne travaille pas (test : maquette « bloqué » et « tout va bien » montrées 5 s à cinq personnes, au moins quatre répondent juste).
2. **Le niveau affiché est le niveau appliqué.** Test automatisé : pour chaque combinaison projet, compte, ancien réglage, `settings.level.applied` égale ce que le moteur utilise réellement ; sinon un diagnostic est présent.
3. **Aucun blocage silencieux.** Tout état où des éléments attendent et aucun agent ne tourne a au moins un diagnostic, avec un bouton qui corrige en un geste.
4. **Chaque réglage dit d'où il vient.** Aucune ligne sans source ; la contradiction est visible en haut de page.
5. **Tout est cliquable jusqu'à la session.** Un élément ouvre son travail et celui de ses travaux liés en un clic ; aucune session invisible.
6. **Même histoire partout.** Web, terminal, push et Telegram affichent la phrase d'état produite par le daemon, mot pour mot.
7. **Budget de contrôles.** Bureau 8 et mobile 5 dans l'état « tout va bien » ; mesurés : 8 et 5.
8. **Aucun débordement.** Pas de défilement horizontal de 375 à 1920 px, aucun mot coupé, états vide, erreur et texte long couverts (`pnpm -C web/app e2e:overflow`).
9. **Plus de second système.** Les routes Goals et Tickets sont retirées ou redirigées, et le backlog est la seule source des éléments.
