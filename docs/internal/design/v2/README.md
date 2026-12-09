# Maquettes v2

Point d'entrée visuel : `index.html` (miniatures, filtres Web / TUI / Mobile, liens). Mots et ton : `glossary.md`. Chaque écran a une fiche `.md` à côté de sa maquette (rôle, montré, caché, mots, interactions, états, contrôles mesurés).

Quatre pistes : `accueil/`, `travail-demarrer/`, `session-reglages/`, `autonomie/` (voir son `README.md`). Chaque page existe en anglais (`x.html`) et en français (`x.fr.html`), avec des captures 1440 px et 390 px dans `captures/`.

## Principes

1. **Une question, une réponse.** L'accueil répond à « qu'est-ce que j'ai à faire ? » en cinq secondes, avec UNE carte « À toi maintenant ».
2. **Une décision = sa conséquence.** Toute carte dit ce qui change, ce qui ne change pas et combien de temps on peut annuler.
3. **Rien à configurer pour commencer.** Une phrase suffit ; pile, dossier et premiers éléments sont décidés par le produit.
4. **Tout ce qui se clique se dit.** La barre « Dis-moi » et la palette (`⌘K`) sont le chemin unique vers la recherche, le nouveau projet, les réglages.
5. **Peu de contrôles.** Budget visible : 8 sur bureau, 5 sur mobile (une rangée d'onglets ou de pastilles compte pour 1).
6. **Le jargon reste dans le code.** Voir `glossary.md`. Le détail technique est à un geste, jamais par défaut.
7. **Même histoire partout.** Web, mobile, terminal, push et Telegram emploient les mêmes mots et les mêmes chiffres.
8. **Aucune impasse.** Chaque écran a ses états : normal, vide, chargement, erreur, texte long. Jamais de zone blanche ni de « No data ».
9. **Réversible d'abord.** Annuler partout où c'est possible ; l'irréversible montre un aperçu avant l'action.
10. **La couleur ne porte jamais seule le sens.** Forme (plein, creux, tireté) et texte l'accompagnent. Thème sombre et clair.

## Inventaire

Légende : **Maquette** = faite (EN, FR, captures, fiche) ; **Code** = état dans `main` (codé, partiel, à coder) ; **À maquetter** = écran absent.

### Web : accueil et décisions

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Accueil | faite | codé | `accueil/home.md` |
| Carte de décision (standard, irréversible, après réponse) | faite | codé (standard ; irréversible à faire) | `accueil/decision-card.md` |
| Questionnaire par projet (5 étapes) | faite | codé (web ; TUI à coder) | `accueil/questionnaire.md` |
| Barre « Dis-moi » | faite | partiel (textes, erreur « pas compris », aperçu Vas-y/Annuler ; collée en bas à faire) | `accueil/say-bar.md` |
| Palette de commandes | faite | codé | `accueil/palette.md` |
| Briefing du matin | faite | à coder | `accueil/briefing.md` |
| Notifications (push, Telegram) | faite | à coder | `accueil/notifications.md` |
| Visite guidée (3 bulles) | faite | codé | `accueil/tour.md` |

### Web : travail

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Liste | faite | codé | `travail-demarrer/work-list.md` |
| Tableau | faite | codé | `travail-demarrer/work-board.md` |
| Fiche d'élément | faite | codé | `travail-demarrer/work-item.md` |
| Tri des idées | faite | codé | `travail-demarrer/work-triage.md` |
| Jalons et santé | faite | codé | `travail-demarrer/work-milestones.md` |
| Frise | faite | codé | `travail-demarrer/work-timeline.md` |
| Livraison (relire et fusionner) | faite | codé (`/livraison`) | `travail-demarrer/delivery.md` |
| Composants du travail (statuts, pastilles, anneau, ajout rapide) | faite | codé | `travail-demarrer/components.md` |
| États vides, chargement, erreur | faite | codé | `travail-demarrer/empty-states.md` |

### Web : premier lancement

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| 1 · Ton idée | faite | codé | `travail-demarrer/start-1-phrase.md` |
| 2 · Le plan | faite | codé (sans pile technique ni durées) | `travail-demarrer/start-2-plan.md` |
| 3 · Première victoire | faite | codé | `travail-demarrer/start-3-first-win.md` |
| Importer un projet | faite | partiel (ouvre Nouveau projet ; phrase vide = lecture du dépôt) | `travail-demarrer/start-4-import.md` |

### Web : session, suivi, réglages

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Session | faite | codé (pas-à-pas en phrases, puce de profil, phrase du diff, quota en mots) | `session-reglages/session.md` |
| Journal d'activité | faite | codé | `session-reglages/journal.md` |
| Usage et quotas | faite | codé | `session-reglages/usage.md` |
| Système | faite | codé | `session-reglages/system.md` |
| Réglages (5 groupes + Avancé) | faite | codé | `session-reglages/settings.md` |
| Permissions (3 profils) | faite | codé | `session-reglages/permissions.md` |
| Projets et ordinateurs | faite | codé | `session-reglages/projects.md` |

### Web : états du produit

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Chargement | faite | codé (squelettes de l'accueil) | `session-reglages/state-loading.md` |
| Erreur serveur | faite | codé (bandeau, réessayer) | `session-reglages/state-error.md` |
| Page introuvable (404) | faite | codé | `session-reglages/state-404.md` |
| Hors ligne (et file d'attente) | faite | codé (bandeau ; file d'attente à faire) | `session-reglages/state-offline.md` |
| Démarrage du moteur (503) | faite | codé (bandeau) | `session-reglages/state-starting.md` |
| Mise à jour disponible | faite | à coder | `session-reglages/state-update.md` |
| Installer le service | faite | codé (offre, textes) | `session-reglages/state-service.md` |

### Web : autonomie

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Autonomie (`/autonomie`) | faite | à coder (design seulement ; le niveau d'autonomie existe comme composant, pas l'écran) | `autonomie/overview.md` |
| Élément | faite | à coder | `autonomie/item.md` |
| Niveau (trois cartes) | faite | codé (`ui/Autonomy.tsx`) | `autonomie/level.md` |

### Terminal (TUI)

| Écran | Maquette | Code | Fiche |
|---|---|---|---|
| Écran de démarrage | faite | codé | `session-reglages/tui-start.md` |
| Pied de page | faite | codé | `session-reglages/tui-footer.md` |
| Panneau des agents | faite | codé | `session-reglages/tui-agents.md` |
| `/status` | faite | codé | `session-reglages/tui-status.md` |
| Aide des raccourcis | faite | codé | `session-reglages/tui-help.md` |
| Autonomie (`/autonomy`) | faite | à coder | `autonomie/tui.md` |
| Questionnaire `/inbox` | faite | partiel (barre « 3 sur 16 » ; reste : pourquoi, ce qui se passe, plus tard, résumé) | `accueil/questionnaire-tui.md` |

### Mobile

Pas de pages séparées : chaque maquette web a sa capture 390 px et son comportement mobile écrit dans sa fiche (barre « Dis-moi » collée en bas, pastilles défilantes, frise en trois cartes, livraison en moins d'une minute). Le filtre Mobile de `index.html` les montre.

### Composants transversaux

| Composant | Où il vit | Code |
|---|---|---|
| Carte de décision | accueil, notifications, questionnaire | codé |
| Ligne de projet | accueil, projets | codé |
| Barre « Dis-moi » et palette | toutes les pages | codé |
| Statuts, pastilles, anneau de jalon, ajout rapide, puces de vue | travail | codé |
| Bandeau d'erreur avec « Réessayer » | toutes les pages | codé |
| Squelettes de chargement | toutes les pages | codé |
| Toast « Annuler » | toutes les actions réversibles | à coder |
| Sélecteur d'autonomie à trois niveaux | réglages, permissions, session, page Code (`ui/Autonomy.tsx`) | codé |
| Bulle de visite guidée | accueil | codé |
| Encadré terminal (titre, pied, raccourcis) | TUI | à coder |

### À maquetter (trous repérés)

Ces écrans existent dans le produit ou sont nécessaires et n'ont pas encore de maquette.

| Écran | Pourquoi |
|---|---|
| Appairage et connexion (premier accès, nouvel appareil) | première porte du web, aujourd'hui technique |
| Résultats de recherche | la palette renvoie vers une page quand la liste est longue |
| Fil de session dans le TUI (récit, outils repliés, sous-agents) | écran où l'on passe le plus de temps |
| Demande de permission dans le TUI et le web (carte d'autorisation) | doit réutiliser la carte de décision |
| Menu des commandes `/` dans le TUI | découverte des commandes |
| Vue d'un sous-agent (web et TUI) | vide dans le produit actuel (A1-003) |
| Réglages des notifications (push, Telegram, heures calmes) | le briefing et les push en dépendent |
| Comptes et offre (abonnement, bascule de compte) | lié à Usage et quotas |
| Terminal intégré (page Code) | page web existante sans maquette |
| Installation de l'appli (PWA) et premier lancement mobile | la visite guidée suppose qu'elle est faite |
| Équipe et partage (inviter, rôles) | quand plusieurs personnes utilisent un projet |
| Aide et contact (signaler un problème avec le journal joint) | sortie de toute impasse |

## Ordre de codage recommandé (par valeur pour la personne)

1. **Distribution du web dans le binaire** (A1-001 de `audit-web-2026-12.md`) : sans elle, rien de ce qui suit n'est visible.
2. **États du produit** (chargement, erreur, hors ligne, démarrage 503, 404) : petit, transversal, supprime les écrans cassés tout de suite.
3. **Carte de décision, accueil, barre « Dis-moi »** : le coeur. Répond à « qu'est-ce que j'attends ? » et remplace la navigation par la phrase.
4. **Notifications (push, Telegram) avec la carte de décision** : permet de répondre sans ouvrir l'appli.
5. **Travail : liste, fiche d'élément, composants** : la vraie surface du quotidien.
6. **Livraison** : relire et publier depuis le téléphone, remplace la page de pull request.
7. **Premier lancement (1 à 3) et import** : transforme la première minute ; à coder avec la visite guidée.
8. **Questionnaire par projet (web puis `/inbox`)** : vide la file de questions en trois minutes.
9. **Palette de commandes** : accélère tout ce qui existe déjà.
10. **Permissions, Réglages, Système** : remplace les listes de règles par trois profils et cinq groupes.
11. **TUI : pied de page, démarrage, `/status`, aide, panneau des agents** : même promesse que le web, à faible coût.
12. **Session et journal** : relecture en phrases.
13. **Briefing du matin, tri des idées, tableau** : valeur forte une fois les données propres.
14. **Jalons et santé, frise, usage et quotas, projets et ordinateurs** : prévision et gestion.
15. **Mise à jour et installation du service** : confort, après le reste.

## Défauts du produit actuel que ces maquettes corrigent

- Le binaire publié n'embarque pas le client web (A1-001).
- « Go » annoncé dans le TUI, rien ne démarre et aucun message d'échec (A1-002).
- La vue d'un sous-agent est vide (A1-003).
- Du jargon partout (framing, pilot, Seen, Accept, Background session, objective, node, backlog_file, slug de jalon) : remplacé par le glossaire.
- Aucune réponse à « qu'est-ce que j'ai à faire ? » : l'accueil et le briefing la donnent.
- Les décisions sont posées sans leur conséquence ni délai d'annulation : la carte les impose.
- Beaucoup de réglages à plat et une liste de règles de permission : cinq groupes, trois profils, le reste dans Avancé.
- Une erreur 503 brute au démarrage du moteur : écran d'attente rassurant.
- Pas d'état vide, de chargement ni d'erreur cohérents : une référence unique et des états sur chaque page.
- Hors ligne confus : ce qui est sûr et ce qui est en file est dit clairement.
- Pull request exposée telle quelle : Livraison en moins d'une minute, sans lire de code.
- Aucune prévision de date : jalons avec verdict en une phrase.
- Journal de logs : phrases datées.
- Quotas illisibles : « combien me reste-t-il ? » en une réponse.
- Installer le service par commande : offre unique et simple dans l'interface.
- Mobile traité en réduction du bureau : barre « Dis-moi », pastilles défilantes, cartes à la place des tableaux.
- Terminal et web qui ne se ressemblent pas : mêmes mots, mêmes chiffres, même parcours (`/inbox`, `/status`).
