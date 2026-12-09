# Audit A1 : web et parcours clés du binaire (2026-12-06)

Cahier des charges : `decisions.md`, « Audit complet du web et du binaire (2026-12-06) ». Confronté à « Charge
cognitive et usage intensif », « Retours d'usage : file, sous-agents, récit du TUI », « Projets, groupes et hôtes »,
« Mode auto dans Shift+Tab », « Rendu du fil dans le web » et à `specs/2-web.md`. Base du cadrage des corrections.

## En-tête

- **Build audité :** `~/.local/bin/tmrw` `0.1.0-nightly.1` (commit `a6a344da`, construit le 2026-12-06), daemon réel
  en service systemd sur `127.0.0.1:7420`. Les lots livrés après `a6a344da` (P8a, P8b, P9, 13 commits jusqu'à
  `6ed689ff`) ne sont pas dans ce build : un problème noté ici peut y être déjà corrigé.
- **Le front web n'est pas dans ce binaire** (A1-001). Pour auditer le web malgré tout, le front a été servi à part :
  le `dist` du slot 6 (construit à 18:18 sur `2b272bf1`, dont `web/app/src` est identique à celui de `a6a344da`),
  derrière un petit relais local (port 17422) qui transmet `/api` au daemon isolé en réécrivant `Host` et `Origin`.
  Les constats « faux hors ligne » et lenteurs de chargement sont donc à confirmer sur un binaire avec front.
- **Instance isolée :** HOME, `XDG_*` et `XDG_RUNTIME_DIR` à part (d'abord sous `/tmp`, refaite sous `~/.cache` car le
  registre refuse les dossiers temporaires), `web.port` 17421, `tmrw daemon run` au premier plan, deux dépôts de démo
  (`demo-api`, `demo-site` avec `docs/backlog.md`). Fournisseur scripté : le binaire n'en a pas ; un faux point
  d'accès Anthropic local (SSE, réponses texte, Markdown, `Bash`, `Task`) branché par `ANTHROPIC_BASE_URL` et
  `ANTHROPIC_AUTH_TOKEN`. Coût réel : 0 $.
- **TUI :** `tmux` absent de la machine ; terminal piloté par un pty 200×50 et l'émulateur `pyte` (styles et couleurs
  non visibles, les résidus d'affichage sont à confirmer dans un vrai terminal).
- **Navigateur :** Playwright MCP relié au Chrome de la personne (onglet parfois mis en arrière-plan, rendu gelé,
  pas de PWA installable possible) ; machine sous forte charge (load 20 à 29, builds cargo des slots) et disque plein
  pendant ~10 min (ENOSPC, causé par les `target` des slots). Les temps mesurés sont bruités.
- **Passe réelle en lecture seule :** `tmrw doctor`, `daemon status`, `project list`, `group list`, `agents`,
  `stats`, `web devices`, journal du daemon, `curl` sans jeton sur 7420. Rien lancé, approuvé, supprimé ni réglé.

### Non testé, et pourquoi

- Web sur le daemon réel (PWA, données réelles, Web Push, flotte Claude Code/opencode, bascule de compte) : pas de
  front dans le binaire (A1-001) ; appairer le navigateur au daemon réel aurait écrit dans `devices.json`.
- Vraies sessions Haiku : non lancées (le faux fournisseur couvrait les parcours ; pas de copie d'identifiants).
- Web : file de messages et sous-agents dans le fil, Code (terminal WebSocket non relayé), Pull requests, Livraison,
  Objectifs/Tickets en écriture, raccourcis de page (`g` + lettre), palette en détail, 768 px pour la page Session,
  PWA installée : navigateur trop instable sur la fin (timeouts de 15 à 30 s, onglet fermé par Ctrl+K).
- Hors ligne réel (`setOffline`) : capture prise, comportement au rechargement non vérifié.
- Ajout d'office du dépôt au lancement du TUI hors `/tmp` : non vérifié (projets ajoutés à la main avant).
- Hors périmètre : Lighthouse, accessibilité, sécurité.

## Synthèse

| Priorité | Nombre |
|---|---|
| P0 | 1 |
| P1 | 6 |
| P2 | 20 |
| P3 | 14 |

Les captures sont dans `/home/sycatle/Workspace/tomorrow-dev/.playwright-mcp/` (`a1-*.png`).

## P0, bloquant

### Distribution

**A1-001 · Le binaire publié n'embarque pas le client web**
- Reproduction : ouvrir `http://127.0.0.1:7420/` (daemon réel) ou le port du daemon isolé ; `strings ~/.local/bin/tmrw | grep "not built in"`.
- Attendu : la Vue de la PWA.
- Observé : page « The web client is not built in … Build it with Node and pnpm … `--features web` ». `release/release.sh`
  (l. 65) construit `cargo zigbuild … -p tmrw` sans `--features web` et sans `pnpm -C web/app build` ; la nightly et
  la stable sont donc sans web. Tout le web est inaccessible sur le poste et le téléphone.
- Capture : sortie `curl` (texte ci-dessus) ; la Vue servie à part : `a1-vue-1280-dark.png`.

## P1, gênant au quotidien

### TUI : pilote et sous-agents

**A1-002 · « Go » annoncé, rien ne démarre**
- Reproduction : `demo-site` (backlog à 2 items, projet du registre, pilote actif), reprendre une session, Entrée sur
  saisie vide.
- Attendu : l'item suivant part en session (décision « Pilote actif par défaut »).
- Observé : « Go: the next item of …/demo-site starts », puis rien : `tmrw agents` vide, aucune requête au
  fournisseur, rien dans le journal du daemon, aucun message d'échec.
- Capture : terminal (texte).

**A1-003 · La vue d'un sous-agent est vide**
- Reproduction : lancer deux sous-agents (`Task`), Ctrl-T, choisir un agent, Entrée (pendant et après son travail).
- Attendu : son récit complet en direct (décision « Sous-agents visibles »).
- Observé : en-tête « general-purpose · live · ctrl+x ctrl+k stops · esc back · enter refreshes · write to it: » puis
  écran vide, même une fois l'agent « ended » avec un `Bash` exécuté.

**A1-004 · Entrée dans le panneau Agents envoie la saisie**
- Reproduction : texte non vide dans la saisie, Ctrl-T, ↓, Entrée.
- Attendu : ouvrir l'agent choisi (« enter opens »).
- Observé : le texte de la saisie part comme message à l'agent principal ; le panneau reste sur « No plan yet ».

### Web : sessions et projets

**A1-005 · Une session reçoit la mission d'un autre projet, et Nouvelle session ignore le projet choisi**
- Reproduction : `/nouvelle?p=demo-site`, lancer « markdown » ; puis `/nouvelle?p=demo-api`, lancer « slow ».
- Attendu : session dans `demo-site` pour la première ; mission seulement du backlog du projet.
- Observé : les deux sessions partent dans `demo-api` (`/api/route?p=…demo-api` alors que l'URL dit `demo-site`) et
  leur panneau Mission affiche « ATTENDENT 1 · #1 Ajouter une page contact (objective: ) », item du backlog de
  `demo-site`.
- Capture : `a1-session-markdown-1280-dark.png`, `a1-nouvelle-1280-dark.png` (session « slow »).

**A1-006 · Nouvelle session dit que toutes les places sont prises**
- Reproduction : `/nouvelle`, projet sans plafond, aucune session au travail.
- Attendu : départ immédiat annoncé.
- Observé : « Les 0 places de /home/…/demo-api sont prises : elle démarre dès qu'une se libère. Changer le plafond »,
  juste au-dessus de « Hôte ce poste · 8 places libres » ; la page Sessions dit « sans plafond ». La session part
  quand même : le message est faux et fait hésiter à chaque lancement.

**A1-007 · Sessions inactives comptées comme décisions qui t'attendent**
- Reproduction : deux TUI ouverts sans question en cours ; page Sessions et Vue.
- Attendu : « T'attend » ne compte que les questions, permissions et revues.
- Observé : Sessions affiche « 2 t'attendent · une décision de toi et elles repartent » avec « waiting for a message »
  et un bouton « Trancher » ; la Vue dit « T'attend 0 · rien ». Bruit permanent et contradiction entre pages.
- Capture : `a1-sessions-1280-dark.png`.

## P2, défaut visible

### TUI

**A1-008 · Les sous-agents se confondent et disparaissent de la liste**
- Reproduction : deux sous-agents (« Explorer le dépôt », « Lire le README »), Ctrl-T pendant puis après.
- Attendu : une ligne par agent, ce qu'il fait, durée, dernier outil ; arrêtés/échoués en rouge.
- Observé : les deux lignes deviennent « general-purpose Liste les fichiers du dépôt · 6s · Bash » (description du
  dernier `Bash`, identique) ; une fois finis, ils quittent la liste (une fois sur quatre il en restait un seul).

**A1-009 · La file n'est pas visible pendant le streaming**
- Reproduction : envoyer « slow » (réponse lente), taper deux messages pendant le stream.
- Attendu : chaque message en attente en bulle grisée, en entier, en bas du récit.
- Observé : rien au-dessus de la saisie pendant le stream, seulement « Press up to edit queued messages, Enter to send
  them now » au pied ; les messages apparaissent après le tour.

**A1-010 · L'état poussé vide s'affiche à chaque réponse**
- Reproduction : toute réponse simple, TUI et web.
- Observé : « Done: nothing / Running: nothing / Next: nothing » (TUI) et « Fait : rien / En cours : rien » (web) après
  chaque tour, même pour « bonjour ». Contraire au but de charge cognitive.
- Capture : `a1-session-markdown-1280-dark.png`.

**A1-011 · Bilan d'interruption faux**
- Reproduction : sous-agents en fond, Échap.
- Observé : « Interrupted · 13 edits kept · 6 results kept · 2 background tasks still running » sans aucune édition ;
  la ligne d'état dit « nothing waits » pendant que 2 tâches tournent ; le choix « s stop the background tasks too »
  disparaît dès qu'une notification d'agent relance un tour, et la touche `s` finit dans la saisie.

**A1-012 · Résidus d'affichage après l'écran de confiance et l'accueil**
- Reproduction : premier lancement dans un dossier inconnu, « Yes, I trust », Échap sur l'accueil.
- Observé : des fragments de l'écran de confiance restent mêlés au récit (« ❯ Yes, I trust this folder » en bas,
  « eated or one you trust? … » dans l'en-tête), des mots du récit sur la ligne de séparation du pied ; Ctrl-L ne
  redessine pas. Vu avec `pyte`, à confirmer dans un vrai terminal.

**A1-013 · Pilote et Go dans un dossier hors registre : message sans issue**
- Reproduction : TUI dans un dépôt non enregistré (ici sous `/tmp`, refusé par le registre), Meta+A puis Entrée vide.
- Observé : « Pilot: this folder is not a project of the daemon: add it to pilot its backlog » sans la commande
  (`tmrw project add`, `/project add`) ; dans ce cas l'ajout d'office ne se fait pas et rien ne le dit.

### Web

**A1-014 · Chemins absolus à la place des noms de projet**
- Reproduction : Sessions, Nouvelle session, Capacité, Journal, en-tête de session.
- Observé : « /home/sycatle/.cache/…/Workspace/demo-api » partout, alors que la barre latérale dit « demo-api ».
- Capture : `a1-sessions-1280-dark.png`, `a1-capacite-1280-light.png`.

**A1-015 · Titre de session tiré de la réponse, Markdown brut**
- Observé : titres « Voici le **bilan** : » et « mot0 mot1 mot2 … » (début de la réponse, astérisques visibles) au lieu
  de la demande ; repris tels quels dans Capacité. Les sessions sans titre : « Untitled » ; ailleurs l'identifiant
  court (« 136a1648 »).
- Capture : `a1-session-1280-light.png`, `a1-capacite-1280-light.png`.

**A1-016 · Le chargement s'affiche comme un état vide**
- Reproduction : ouvrir Système, Journal ou la Vue juste après l'appairage.
- Observé : Système « Rien pour l'instant · Un seul appareil » puis, 4 s plus tard, hôtes, sandbox et maintenance ;
  Journal et Vue entièrement vides plusieurs secondes ; la barre latérale « 0 projets · 0 hôte(s) » pendant ce temps.
- Capture : `a1-journal-1280-dark.png`, `a1-vue-empty-1280.png`.

**A1-017 · Bandeau « Hors ligne » alors que le daemon répond**
- Reproduction : naviguer de page en page (Système, Capacité).
- Observé : « Hors ligne. Dernier état reçu, actions désactivées, reconnexion automatique » quelques secondes, API en
  200. Vu derrière le relais de l'audit : à confirmer sur un binaire avec front.
- Capture : `a1-capacite-1280-light.png`.

**A1-018 · Page Session : panneau latéral ouvert par défaut par-dessus le fil à 1280 px**
- Observé : le panneau Session (Todos, Mission, Contexte, Détails) recouvre la moitié droite, coupe les actions de
  l'en-tête (« Récit », « Revue », « Exporter », « Terminer ») et le compositeur ; à 1920 px il est à côté.
- Capture : `a1-session-1280-light.png`, `a1-session-1920-dark.png`.

**A1-019 · Capacité : graphe du cache qui déborde**
- Observé : axe de 70 à 100 % pour une valeur de 0 % (courbe invisible) et un aplat gris qui sort du cadre et recouvre
  le tableau « Sessions les plus gourmandes » ; « Par projet · 7 jours » vide.
- Capture : `a1-capacite-1280-light.png`.

**A1-020 · Téléphone (390 px)**
- Observé : Vue, saisie tronquée en plein mot avec une barre de défilement interne ; Session, le compositeur prend
  ~40 % de la hauteur et affiche l'aide clavier (« Entrée envoie · Maj-Tab mode · Ctrl-R … ») ; page Session vide
  pendant ~30 s avant le premier rendu (API en 1 ms : côté front ou navigateur chargé).
- Capture : `a1-vue-390-dark.png`, `a1-session-390-dark.png`.

**A1-021 · Textes anglais dans l'interface française**
- Observé : « waiting for a message » (Sessions), « Untitled » (Capacité), « Consistent copy in …, the 5 latest kept ·
  none yet », « Journal in … erases the old sessions », « Version … · checked every hour by the installed daemon »
  (Système), « Added 2026-12-06 », appareils « Browser », « Browser 2 » … « Browser 5 » (réel).
- Capture : `a1-systeme-1280-dark.png`.

**A1-022 · Erreurs réseau à chaque lancement de session et sur Extensions**
- Observé : 4 × `POST /api/commands` en 422 au lancement d'une session depuis Nouvelle session ; `GET /api/v1/mcp` en
  501 sur Extensions ; `GET /api/welcome` en 501 au premier chargement ; `GET /api/tree?dir=` en 404 sur Code sans
  projet.

**A1-023 · Système : pas d'offre d'installer le service pour un daemon lancé à la main**
- Reproduction : `tmrw daemon run` sans service installé ; Système, `tmrw doctor`.
- Attendu : proposition d'installation (décision « Démon après un redémarrage »).
- Observé : `service_offer: false`, `doctor` dit « Service: not installed · Daemon: running (foreground) » sans
  proposer ; Système dit « checked every hour by the installed daemon » alors qu'il n'y en a pas. L'offre semble
  limitée à l'origine `transient`.
- **Fermé (2026-12-09) :** l'offre vaut pour tout daemon sans service, quelle que soit son origine ; accepter prend la
  place d'un daemon au premier plan comme d'un daemon transitoire ; le refus est mémorisé. Le libellé « checked every hour by the installed daemon » (Maintenance) reste tel quel : il
  décrit le service, que l'offre propose justement d'installer.

### Daemon et CLI

**A1-024 · Port web occupé : échec silencieux**
- Reproduction : deux daemons avec le même `web.port`.
- Observé : seul le journal dit « [web] not started: Address in use » ; `daemon run`, `daemon status` et `doctor` n'en
  disent rien, le web reste mort.

**A1-025 · Le web écoute 8 à 10 s après le démarrage du daemon**
- Observé : isolé 19:13:33 → 19:13:41 ; réel 18:34:55 → 18:35:05 (`daemon.log`). La PWA est déconnectée pendant ce
  temps à chaque redémarrage ou mise à jour.
- **Fermé (2026-12-09) :** le port s'ouvre avant le chargement et répond 503 « démarrage » ; la PWA redemande sans erreur.

**A1-026 · API lente à froid**
- Observé (curl direct, sans relais, machine chargée) : `/api/snapshot` 8,6 s au premier appel puis 9 à 900 ms,
  `/api/system` 2,0 s, `/api/starters` 1,9 s, `/api/prs` 2,2 s à chaque appel.
- **Fermé (2026-12-09), selon la décision du jour :** la lenteur du premier appel est absorbée par le 503 « démarrage »
  (A1-025) ; `/api/system` ne bloque plus (A1-020). Les 2 s de `/api/starters` et `/api/prs` à chaque appel restent
  des lectures de `gh` et du disque, hors démarrage.

**A1-027 · `tmrw session list` affiche du JSON brut**
- Observé : chaque ligne montre le tableau JSON des blocs `<system-reminder>` (mémoire, environnement) au lieu du
  titre ou de la demande ; illisible.

## P3, finition

**A1-028 · TUI, aide de départ sans `auto`** : « Shift+Tab changes the permission mode: default, acceptEdits, plan ».

**A1-029 · TUI, écran d'accord du mode auto** : s'affiche en haut, sans cadre, par-dessus le récit ; Shift+Tab est
sans effet tant qu'il est ouvert (le pied reste sur « plan »), sans indication.

**A1-030 · TUI, écran de confiance** : occupe les 50 lignes avec un cadre vide, choix par défaut « No », texte collé
au cadre, « tmrw'll be able to … ».

**A1-031 · TUI, ligne « Permissions dialog dismissed »** dans le récit à chaque fermeture de `/permissions`.

**A1-032 · CLI silencieuse quand c'est vide** : `tmrw project list`, `group list`, `agents` n'écrivent rien.

**A1-033 · `tmrw project add` sous `/tmp`** : « … is gone, temporary or a build tree » sans dire lequel ni pourquoi.

**A1-034 · `tmrw daemon stop`** refuse un daemon au premier plan sans `--any`.

**A1-035 · `tmrw doctor` (réel)** : `~/.claude/settings.json` listé deux fois dans « Configuration ».

**A1-036 · Vue, suggestions fictives** : « où en est la tranche 2 ? », « lance #87 », « pause perso jusqu'à 15:00 »
sur une instance vide.

**A1-037 · Pluriels à parenthèses** : « 1 hôte(s) », « 2 autre(s) session(s) t'attendent », « 6 session(s) in 24 h ».

**A1-038 · Panneau Session vide** : « (objective: ) », Détails (Worktree, Journal, Hôte) sans valeur, Contexte
« 0k / 0k », compaction « 0 k ».

**A1-039 · Système** : « Activer les notifications iciPar type d'événement » (espace manquant).

**A1-040 · Session finie** : le compositeur propose « Réorienter l'agent… il en tient compte au prochain point
d'arrêt » alors que rien ne tourne.

**A1-041 · Ordre des versions** : le daemon réel est passé de `0.1.0-nightly.202612051837` à `0.1.0-nightly.1`, plus
petit en SemVer ; `doctor` dit « up to date ». Sans effet aujourd'hui, à garder en tête pour tout comparateur.

## Ce qui marche (pour cadrer)

- Mode auto dans Shift+Tab : cycle `default → acceptEdits → plan → auto`, accord demandé une fois puis retenu.
- `/permissions` : onglets Recently blocked, Allow, Ask, Deny, Workspace.
- Ctrl-O : mode navigation du récit (j/k, tours, échecs, replis).
- Meta+A coupe et relance le pilote d'un projet du registre.
- Rendu Markdown du fil web (tableau, cases, code coloré, barré) et colonne de lecture.
- Lecture seule réelle : `doctor` sans panique, daemon en service, quotas du compte affichés.
