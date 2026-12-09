# Défauts de Claude Code absents de tmrw (2026-12-09)

Audit en lecture seule de Claude Code 2.1.332 (chaînes du binaire installé : schéma des réglages, configuration globale
par défaut, sections du prompt système) contre le code de tmrw (`crates/tmrw/src/session/mod.rs`,
`crates/tmrw-context/src/lib.rs`, `crates/tmrw-config`, `crates/tmrw-tools`) et `docs/internal/parity.md`. La matrice de
parité couvre les fonctions ; ce rapport ne traite que les **défauts** et les **textes**. Classé par impact.

Colonnes : cache = risque pour le cache de préfixe (outils, noyau, couche de famille : ADR 0015). « Non » veut dire
que le changement vit hors du préfixe (réglage, comportement local, message système d'un tour).

## Faits mesurés

- Noyau de prompt de tmrw (`DEFAULT_SYSTEM`, `session/mod.rs:166`) : **2 phrases** (identité, « utilise les outils, réponds
  concisément »). Claude Code : un prompt de plusieurs sections (système, `Doing tasks`, `Executing actions with care`,
  `Using your tools`, `Tone and style`, `Text output`, Git, mémoire). L'écart de ton vient de là ; il est traité par
  l'agent « ton », pas ici.
- Descriptions d'outils : celles de tmrw sont courtes (Bash : 4 phrases, sans protocole de commit ni de PR ; TodoWrite et
  Edit : un paragraphe). Celles de Claude Code portent les consignes d'usage (quand utiliser TodoWrite, protocole de
  commit, préférer les outils dédiés à `cat`/`grep`).
- Réglages de Claude Code reconnus par le schéma de la compétence `update-config` mais **sans lecture dans le code de
  tmrw** : `autoCompactEnabled`, `showTurnDuration`, `showMessageTimestamps`, `terminalProgressBarEnabled`,
  `fileCheckpointingEnabled`, `respectGitignore`, `autoScrollEnabled`, `todoFeatureEnabled`, `includeGitInstructions`,
  `attribution` / `includeCoAuthoredBy`, `copyFullResponse`, `messageIdleNotifThresholdMs`.

## Tableau

| Écart | Claude Code | tmrw | Impact | Cache | Recommandation | Appliqué |
|---|---|---|---|---|---|---|
| Noyau du prompt système (ton, style, sécurité, tâches) | Sections `Tone and style` (pas d'emojis, réponses courtes, `fichier:ligne`, pas de deux-points avant un outil), `Doing tasks`, `Executing actions with care` | 2 phrases + couche de famille | Fort (ton, sur-explication, actions risquées sans demande) | Oui : le noyau est le préfixe | Réécrire un noyau court visant le ton de Claude Code, mesuré au banc (ADR 0015) | Non : agent « ton » |
| Politique d'outils dans le prompt | `Using your tools` : outils dédiés plutôt que `cat`/`sed`, appels parallèles, `Task` pour l'exploration | Seule la couche GPT/Gemini/local le dit ; la famille Claude ne reçoit rien | Fort sur Claude : plus de `cat`/`grep` en Bash, moins de parallélisme | Oui | Dans le noyau (agent « ton ») | Non : agent « ton » |
| Consignes d'usage dans les descriptions d'outils (Bash : commit et PR, TodoWrite : quand l'utiliser, Task : quels agents) | Longues, versionnées avec le binaire | Courtes | Moyen : commits sans protocole, TodoWrite sous-employé | Oui : les outils ouvrent la requête | Ajouter en une seule fois, puis rebaser les empreintes du banc de cache ; pas au fil de l'eau | Non : `a-trancher.md` |
| Auto-compaction coupée par `autoCompactEnabled: false`, `DISABLE_AUTO_COMPACT`, `DISABLE_COMPACT` | Honorés ; `DISABLE_COMPACT` coupe aussi `/compact` | Ignorés : le modèle de coût compacte quand même | Moyen : une personne qui coupe la compaction dans ses réglages Claude la subit (surprise, perte de contexte) | Non | Honorer les trois pour la compaction automatique ; `/compact` reste (volontaire) | Oui : `session/auto_compact.rs`, test inclus |
| Co-auteur et lien dans les commits et les PR (`attribution`, `includeCoAuthoredBy`, défaut `true`) | Ajoute `Co-Authored-By: Claude` et « Generated with Claude Code » | Rien n'est ajouté ; les réglages sont ignorés | Faible (esthétique) ; conforme à la règle du dépôt : jamais d'attribution | Non | Garder tel quel : un défaut à `false` est le choix de la personne | Non : écart voulu |
| `cleanupPeriodDays` | 30 jours | 90 jours (décision du 2026-12-03), le réglage de Claude Code est lu | Faible : plus de disque, plus d'historique | Non | Garder 90 | Non : écart décidé |
| `showTurnDuration` (« Cooked for 2m 3s », défaut `true`) | Affiche la durée de chaque tour | Pas de durée par tour | Faible : repère utile en long tour, surtout sur VPS | Non | Livrer avec le TUI et le web dans le même lot (type web, `web_bindings`, ts-rs) : trop large pour un écart « sûr » en une passe | Non : `a-trancher.md` |
| `showMessageTimestamps`, `terminalProgressBarEnabled` (OSC 9;4), `autoScrollEnabled`, `copyFullResponse`, `showExpandedTodos` | Réglages d'affichage du TUI (défauts : faux, vrai, vrai, faux, faux) | Non lus | Faible, cosmétique | Non | Au cas par cas, avec une demande réelle | Non |
| `fileCheckpointingEnabled` (défaut `true`) pour `/rewind` | Instantanés avant édition, coupables par réglage | Points de contrôle propres (`checkpoints.rs`), pas de coupure par ce réglage | Faible | Non | Lire le réglage pour couper les instantanés | Non |
| `respectGitignore` (défaut `true`) de l'ouvreur de fichiers | Filtre les suggestions `@` | Glob et Grep respectent déjà `.gitignore` ; `CLAUDE_CODE_GLOB_NO_IGNORE` lu | Négligeable | Non | Rien | Non |
| `includeGitInstructions` (défaut `true`) | Retire le protocole de commit et de PR du prompt quand `false` | Il n'y a pas de protocole à retirer | Aucun tant que les descriptions d'outils restent courtes | Oui, si le protocole est ajouté | À lire lors de l'ajout du protocole (ligne « descriptions d'outils ») | Non |
| `messageIdleNotifThresholdMs` (60 000), `taskCompleteNotifEnabled`, `inputNeededNotifEnabled`, `agentPushNotifEnabled` | Notifications de terminal à l'inactivité, à la fin d'une tâche, à une demande | `preferredNotifChannel` lu (`attention.rs`), `inputNeededNotifEnabled` seulement dans le schéma | Faible à moyen sur VPS (on ne regarde pas l'écran) | Non | Lier les trois booléens à l'événement de fin de tour déjà émis | Non |
| Rappels système (`<system-reminder>` : todo, fichier modifié, sortie de plan) | Injectés en cours de conversation | Équivalents livrés (parité, ligne « Messages système en cours de conversation ») ; texte différent | Faible | Non : messages d'un tour | Rien | Non |
| Thème, mode vim, ligne de statut, première ouverture (confiance du dossier) | `dark`, `normal`, aucune, dialogue de confiance | Livrés (lignes de parité 263, 500, 503, 506) | Aucun | Non | Rien | Non |
| Commandes slash par défaut | Jeu de `/commands` de Claude Code | Livré (parité) ; la liste exacte n'a pas été recomparée commande par commande dans cet audit | Inconnu | Non | Comparer `claude --help` aux `/` de `tmrw` en une passe dédiée | Non |
| Modèle, effort, permissions par défaut | Dépendent du plan ; mode `default` | Défaut `claude-sonnet-5-5`, mode `default`, effort propre à la famille (`Profile::effort`) | Hors périmètre de mesure : le défaut de Claude Code dépend du compte | Non | Rien | Non |

## Limites

- Les valeurs par défaut de Claude Code viennent de la configuration globale embarquée dans le binaire (thème `dark`,
  `autoCompactEnabled` vrai, `showTurnDuration` vrai, `todoFeatureEnabled` vrai, `fileCheckpointingEnabled` vrai,
  `respectGitignore` vrai, `messageIdleNotifThresholdMs` 60 000) et de l'aide du schéma (`cleanupPeriodDays` 30,
  `includeCoAuthoredBy` vrai). Le texte des prompts n'est pas recopié ici (ADR 0015) ; il sert de référence de
  comportement.
- Rien n'a été écrit dans les fichiers de Claude Code.
