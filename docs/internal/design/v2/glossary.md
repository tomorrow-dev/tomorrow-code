# Product glossary / Glossaire produit

Every word the person reads in tmrw (web, terminal, push, Telegram) comes from here. Internal words stay in the code, the specs and the logs; they never reach a screen. Index of all screens: `index.html`.

---

## English

### Words to ban, and what to say instead

| Internal word | Say instead | Example |
|---|---|---|
| framing, scoping | questions (“16 questions”), “Project questions” | “16 questions are waiting.” |
| pilot, autopilot | “Hands-off” (autonomy level), “works on its own” | “Hands-off: I only ask when it matters.” |
| Seen | Read (or nothing; do not show read receipts) | |
| Accept (a proposal) | Add to my list, Do it | “Add to my list” |
| Accept (a decision) | the verb of the action: Publish now, Install, Merge | “Publish now” |
| Reject, Dismiss | Not now, Skip, Don't do it | “Not now” |
| Background session | “Working in the background” | “3 pieces of work in the background” |
| session (in the list) | piece of work, task | “This task is waiting for you” |
| objective | goal | “Goal: launch by 15 January” |
| milestone slug, milestone id | the milestone's name or date | “Beta, 15 January” |
| node | step, item | |
| ticket, issue, backlog item | item (work item) | “Next 3 items” |
| backlog, backlog_file | to-do list | “Import my to-do list” |
| epic, story | goal, item | |
| triage (verb in UI) | Sort ideas | “Sort ideas (4)” |
| proposed | Idea | |
| blocked_on, dependency | “Waiting for …” | “Waiting for the logo” |
| PR, pull request | review, “changes to review” | “Review and merge” |
| merge | Publish, put live (when it ships); Merge only in Delivery | |
| diff | changes | “See the changes” |
| commit, branch, worktree | never shown; say “your work” or “a copy” | |
| daemon, engine, 503 | “the engine”, “starting up” | “Starting up, one moment.” |
| host, node (machine) | computer | “Your laptop” |
| MCP server, hook, sandbox | “connection”, “check before acting”, “safe space” (in Advanced only) | |
| permission rule, allowlist | permission profile: Careful, Balanced, Hands-off | |
| token, quota, rate limit | “what's left this week” | “62% left until Monday” |
| tool call | action | “It ran 4 actions.” |
| error code, stack trace | a sentence and a button | “I couldn't save. Try again.” |
| agent (alone) | “the assistant” in sentences; “agent” only in the TUI panel | |
| null, undefined, N/A | a real empty state | “Nothing yet.” |

### Words to keep

| Word | Use |
|---|---|
| Up to you | things that wait for the person |
| In progress | things running now |
| Ready to review | finished, waiting to be checked |
| Blocked | cannot move; always say why |
| Next | lined up |
| Idea | proposed, not yet on the list |
| Delivered | shipped and live |
| Other choice | the one secondary button on a decision |
| Tell me | the bar where everything can be said or typed |
| Undo | every reversible action, with the delay |

### Tone rules

- Short sentences. One idea each.
- Start with a verb of action: “Publish now”, “Install qrcode”, “Sort ideas”. Never “Click here”, “Submit”, “OK”.
- Button = verb + object. A decision has one main button and “Other choice”.
- No exclamation mark. No “Oops”, no “Sorry!”. Calm, factual, warm.
- No code, no file path, no command in a sentence. Details are one tap away.
- Say what changes and what does not: “If you publish: … If you don't: …”.
- Say how long: “about 4 minutes”, “undo for 10 minutes”.
- Errors: what happened, what is safe, what to do. “I couldn't reach your laptop. Your work is safe. Try again.”
- Address the person as “you” (FR: “tu”). Name the assistant “I” in short status lines.
- Numbers are digits. Dates are relative when under a week (“Tuesday”), otherwise “15 January”.
- Never use the colour alone to carry a meaning.

### Maximum lengths

| Element | Max |
|---|---|
| Card title (decision, item, notification title) | 60 characters |
| Summary line (row, push body, one-line status) | 120 characters |
| Button label | 24 characters |
| Milestone or project name shown in a row | 32 characters, then an ellipsis |
| Error message (sentence before the button) | 140 characters |
| Push title | 40 characters |

Longer text wraps in cards and is cut with an ellipsis in rows; the full text opens in the detail. Each mockup has a “long text” state that proves it.

---

## Français

### Mots à bannir, et ce qu'on dit à la place

| Mot interne | À la place | Exemple |
|---|---|---|
| framing, cadrage, scoping | questions (« 16 questions »), « Questions par projet » | « 16 questions t'attendent. » |
| pilot, pilote, pilote auto | « Autonome » (niveau d'autonomie), « travaille seul » | « Autonome : je ne demande que si ça compte. » |
| Seen, Vu | Lu (ou rien : pas d'accusé de lecture) | |
| Accept (une proposition) | Ajouter à ma liste, Le faire | « Ajouter à ma liste » |
| Accept (une décision) | le verbe de l'action : Publier maintenant, Installer, Fusionner | « Publier maintenant » |
| Reject, Dismiss | Pas maintenant, Passer, Ne pas le faire | « Pas maintenant » |
| Background session | « Travaille en arrière-plan » | « 3 travaux en arrière-plan » |
| session (dans une liste) | travail, tâche | « Cette tâche t'attend » |
| objective, objectif | but | « But : sortir le 15 janvier » |
| milestone slug, id de jalon | le nom ou la date du jalon | « Bêta, 15 janvier » |
| node, nœud | étape, élément | |
| ticket, issue, item de backlog | élément | « 3 prochains éléments » |
| backlog, backlog_file | liste de choses à faire | « Importer ma liste » |
| epic, story | but, élément | |
| triage (verbe affiché) | Trier les idées | « Trier les idées (4) » |
| proposed | Idée | |
| blocked_on, dépendance | « En attente de … » | « En attente du logo » |
| PR, pull request | relecture, « changements à relire » | « Relire et fusionner » |
| merge | Publier, mettre en ligne ; « Fusionner » seulement dans Livraison | |
| diff | changements | « Voir les changements » |
| commit, branche, worktree | jamais affichés ; dire « ton travail » ou « une copie » | |
| daemon, moteur, 503 | « le moteur », « démarrage » | « Démarrage en cours, un instant. » |
| hôte, nœud (machine) | ordinateur | « Ton portable » |
| serveur MCP, hook, sandbox | « connexion », « vérification avant d'agir », « espace protégé » (dans Avancé seulement) | |
| règle de permission, allowlist | profil de permissions : Prudent, Équilibré, Autonome | |
| token, quota, rate limit | « ce qu'il te reste cette semaine » | « 62 % restants jusqu'à lundi » |
| tool call, appel d'outil | action | « Il a fait 4 actions. » |
| code d'erreur, trace | une phrase et un bouton | « Je n'ai pas pu enregistrer. Réessayer. » |
| agent (seul) | « l'assistant » dans les phrases ; « agent » seulement dans le panneau du TUI | |
| null, undefined, N/A | un vrai état vide | « Rien pour l'instant. » |

### Mots à garder

| Mot | Usage |
|---|---|
| À toi | ce qui attend la personne |
| En cours | ce qui tourne maintenant |
| À relire | terminé, à vérifier |
| Bloqué | ne peut pas avancer ; toujours dire pourquoi |
| À venir | en file |
| Idée | proposé, pas encore dans la liste |
| Livré | publié et en ligne |
| Autre choix | l'unique bouton secondaire d'une décision |
| Dis-moi | la barre où tout se dit ou s'écrit |
| Annuler | toute action réversible, avec le délai |

### Règles de ton

- Phrases courtes. Une idée chacune.
- Commencer par un verbe d'action : « Publier maintenant », « Installer qrcode », « Trier les idées ». Jamais « Cliquez ici », « Valider », « OK ».
- Bouton = verbe + objet. Une décision a un bouton principal et « Autre choix ».
- Pas de point d'exclamation. Pas de « Oups », pas de « Désolé ! ». Calme, factuel, chaleureux.
- Pas de code, de chemin de fichier ni de commande dans une phrase. Le détail est à un geste.
- Dire ce qui change et ce qui ne change pas : « Si tu publies : … Si tu refuses : … ».
- Dire la durée : « environ 4 minutes », « annulable pendant 10 minutes ».
- Erreurs : ce qui s'est passé, ce qui est sûr, quoi faire. « Je n'ai pas joint ton portable. Ton travail est en sécurité. Réessayer. »
- Tutoiement. L'assistant dit « je » dans les lignes d'état courtes.
- Les nombres en chiffres. Les dates relatives sous une semaine (« mardi »), sinon « 15 janvier ».
- Jamais la couleur seule pour porter un sens.

### Longueurs maximales

| Élément | Maximum |
|---|---|
| Titre de carte (décision, élément, titre de notification) | 60 caractères |
| Ligne de résumé (ligne de liste, corps de push, statut d'une ligne) | 120 caractères |
| Libellé de bouton | 24 caractères |
| Nom de jalon ou de projet dans une ligne | 32 caractères, puis ellipse |
| Message d'erreur (phrase avant le bouton) | 140 caractères |
| Titre de push | 40 caractères |

Un texte plus long passe à la ligne dans les cartes et se coupe par une ellipse dans les lignes ; le texte complet s'ouvre dans le détail. Chaque maquette a un état « texte long » qui le prouve.
