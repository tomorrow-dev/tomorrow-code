# Tickets : de l'idée à la livraison prouvée, sans prompt

Cadré le 2026-12-12. Décision : ADR 0022. Complète la spec 4 (vues du travail), dont elle remplace la règle
« 3 colonnes, aucun statut ajouté ».

## 0. Principes

1. **Le ticket est l'unité visible et organisée.** Rien ne se cache : titre, champs, sous-tickets, fil.
2. **Créer suffit.** Un titre lance le flux ; personne n'a à prompter un agent.
3. **Aucune surprise.** Rien n'est codé avant une fiche de cadrage complète ; toute dérive réécrit la fiche.
4. **L'humain n'intervient que pour décider.** Une question n'existe qu'une fois, avec une recommandation.
5. **On sait où on en est partout, en temps réel** (§ 7).
6. **Le système marche sans skill.** tmrw a un cadrage natif ; un skill de cadrage peut remplacer la méthode,
   jamais le contrat de fiche (§ 4).

## 1. Cas d'usage

| Cas | Geste | Ce qui se passe |
|---|---|---|
| Idée en passant (mobile, 10 s) | Titre dans Idées | Rien, sauf détection de doublon. Zéro token. |
| Bug constaté | Capture + phrase | Entre seul dans À cadrer, cadré, corrigé, prouvé. |
| Grosse fonctionnalité | Ticket dans À cadrer | Cadrage avec toi (fil ou « cadrage à deux »), puis tu glisses la carte vers En cours. |
| Retouche évidente | Ticket dans À cadrer | Fiche sans décision ouverte ni validation demandée : En cours puis Fini, sans toi. |
| Planification du lundi | Idées et À cadrer | Glisser pour promouvoir ou valider ; le haut d'En cours montre ce qui démarrera. |

## 2. Tableau : 4 colonnes, une ligne « À toi »

| Colonne | Statuts fichier | Contenu |
|---|---|---|
| Idées | `proposed` | Captures brutes ; rien ne tourne. |
| À cadrer | `framing` (nouveau) | Fiche en cours ou en attente de ta réponse. |
| En cours | `ready` (nouveau, en grisé en haut : « démarre dès qu'un agent se libère »), `doing`, `blocked` | File et travail. |
| Fini | `done` | Livré et prouvé. |

- **La ligne « À toi »**, épinglée au-dessus des colonnes, regroupe toute carte qui a besoin de toi (question,
  test `test`, blocage), quelle que soit son étape ; la carte reste aussi dans sa colonne. C'est le seul endroit
  à regarder ; elle remplace la file « Ce qui attend ta décision ». Vide, elle disparaît.
- **Déplacer une carte, c'est décider** (aucun bouton de validation) :
  - Idées → À cadrer : lance le cadrage ;
  - À cadrer → En cours : valide la fiche avec les recommandations des questions ouvertes ;
  - toute colonne → Idées : met en pause, le travail fait est gardé ;
  - même chose au clavier et dans le TUI (`]` avance, `[` recule) ; un retour arrière est proposé 30 s.
- Les colonnes vides se replient. Les statuts existants gardent leur sens ; le format reste rétrocompatible.

## 3. Cadrage et porte

- Dès qu'un ticket entre dans À cadrer, le pilote lance un agent de cadrage en lecture seule (modèle et effort
  du rôle planificateur ; cache partagé avec les tickets voisins).
- La fiche (§ 4) est écrite dans le ticket et éditable en place ; une modification relance le cadrage sur la
  partie touchée.
- **Porte, appliquée par le harnais sans juger de la taille** : aucune décision ouverte et
  `review: false` → `ready` automatiquement ; sinon le ticket reste dans À cadrer, dans la ligne « À toi ».
- **Silence** : une décision `reversible: true` prend sa recommandation après le délai du projet (2 h par défaut),
  écrite dans la fiche ; une décision irréversible, produit, de production ou de données attend toujours. Le
  délai s'affiche comme une heure : « Je pars sur la liste virtuelle à 16 h 30 si tu ne dis rien ».
- Les sous-tâches deviennent de **vrais sous-tickets** liés au parent, avec leurs dépendances ; le pilote lance
  en parallèle ceux qui ne dépendent de rien, chacun dans un espace Tomorrow Source (ADR 0021).

## 4. Contrat de fiche (natif ou skill)

Champs du frontmatter, lus par le harnais :

```yaml
goal: "…"
criteria: ["…vérifiable…"]
out_of_scope: ["…"]
assumptions: ["…"]
verify: "commande qui prouve que c'est fini"
subtasks: [{ title, after: [] }]
decisions: [{ question, options: [], recommended, reversible: true|false, why }]
review: false            # le cadrage demande-t-il une validation humaine ?
review_reason: "…"
budget_tokens: 40000     # estimation, affichée et suivie
```

La méthode (comment estimer, quand demander une validation, quelles questions poser) appartient au cadrage :
natif dans tmrw, ou fournie par un skill. Le harnais ne lit que ces champs.

## 4 bis. Skills à chaque étape

- À chaque étape (cadrage, exécution, relecture, vérification), l'agent voit les skills activés sur le projet et
  pour l'utilisateur (Superpowers, tomorrow-skills ou autre) et invoque ceux qu'il juge utiles. Le projet peut en
  exclure par une ligne de config.
- Seuls les noms et descriptions sont présents d'office ; un skill n'est chargé que s'il est invoqué. La fiche
  note les skills utilisés et leur coût, compté dans le budget du ticket.
- Une question posée par un skill devient une question du ticket (§ 5), avec recommandation et règle du silence ;
  un skill ne bloque jamais la session en attendant une réponse.
- Une règle de processus d'un skill (demander, ouvrir une PR, faire valider un plan) cède aux décisions du ticket
  et du projet : la porte est celle de la fiche.

## 5. Questions : une seule, où que tu sois

- Une question vit dans le fil du ticket et apparaît dans la session concernée et dans la ligne « À toi ».
  Y répondre à un endroit la règle partout (même mécanisme que les questions des sessions).
- On répond là où on est : la notification, le mail (« ok » valide la recommandation, un autre texte est lu comme
  réponse libre), le terminal, le web. Pas besoin d'ouvrir l'app.
- Options en boutons, recommandée présélectionnée, réponse libre acceptée ; `1`/`2`/`3`, `Entrée`, `J`/`K` au
  clavier ; « tout valider avec les recommandations » sur un lot. Notifications groupées par vague.

## 5 bis. Demande de fusion (cadré le 2026-12-12)

Seulement pour une dépendance que le cadrage n'a pas annoncée (une dépendance annoncée est fusionnée sans
redemander, avec une ligne « Fusionné : ajoute … » et Annuler). Affichée dans « À toi » et sur la carte,
rattachée à l'étape concernée (pas en tête de carte). Contenu, lisible en 5 secondes :

```
Fusionner « Tests de composants » ?                 Ajouter les tests · étape 2/2
Ajoute des tests de composants pour la liste de tâches.
Pourquoi on te demande : ajoute 2 dépendances non prévues au cadrage
  @testing-library/dom 10.4 · @testing-library/user-event 14.6 (dev)
Preuves : 2/2 critères prouvés · pnpm test vert
Fichiers : package.json (+2) · pnpm-lock.yaml · src/list.test.ts (+84)
[ Fusionner ]  [ Ne pas fusionner ]  [ Voir le diff ]
```

« Ne pas fusionner » demande une raison courte ; l'agent retravaille sans la dépendance ou propose une
alternative. Les preuves affichées sont celles de la carte (jamais « tout est vert » face à « 0 sur 2 »).
Plus de valeur brute (« My suggestion merge ») ni de bouton « OK » seul.

## 5 ter. Notifications (cadré le 2026-12-12)

- Rôle : ce qui s'est passé sans la personne, à relire. Ce qui attend une action reste dans « À toi », jamais
  ici. Fil chronologique groupé par ticket : livré, décidé pour toi, bloqué, redémarré.
- Décision prise pour la personne : « Modifier le texte d'une tâche · J'ai choisi : double-clic et bouton
  Modifier », la question en petit, bouton « Changer » (ouvre les options, l'agent s'adapte) à la place de
  « Ask again » ; groupées par ticket, repliées au-delà de 3.
- Erreurs et événements techniques : une phrase humaine (« L'agent d'Initialiser le projet n'a pas pu
  démarrer »), le détail technique replié ; un événement dépassé (ticket livré depuis) disparaît ; les
  doublons sont fusionnés.
- Plus de section « Mes actions » : les actions de la personne s'annulent sur le moment et restent dans le
  Journal. Le libellé trompeur « Decision taken back » disparaît.
- Le badge de la cloche ne compte que les nouveautés non lues de ce fil.

## 6. Ticket, carte, création

- **Création** : un titre suffit (barre du Tableau, `tmrw t "…"`, Cmd-K, mobile avec dictée, capture collée) ;
  formulaire complet optionnel (description, priorité, étiquettes, jalon, parent). Le cadrage préremplit les
  champs vides.
- **Fiche, lue comme un message** : trois lignes à l'ouverture (« Je vais… · Fini quand… · Je ne touche pas
  à… ») ; hypothèses, plan, skills et budget se déplient ; on corrige en écrivant dedans, la partie touchée est
  recadrée.
- **Ticket ouvert** : fiche, sous-tickets, fil (questions, réponses, avancement, livraison), lien vers la ou les
  sessions (l'atelier : outils, diffs, logs). Le ticket est la source de vérité.
- **Carte** : titre, ligne d'état vivante, avancement `2/3` des sous-tickets (repliés, dépliés seulement si l'un a
  besoin de toi). Coût, taille, priorité et skills n'apparaissent qu'au survol ou sur alerte (« coût ×1,6
  prévu », « périmètre modifié »).
- **Livraison** : dernière ligne du fil, une phrase, la preuve, un lien « essayer », avant/après si un œil humain
  est utile. Répondre à la livraison (« le bouton est trop petit ») rouvre le ticket ou crée un sous-ticket.

## 6 bis. Vue Graphe (cadré le 2026-12-12)

Quatrième vue de Travail, à côté de Liste, Tableau et Frise ; mêmes filtres et même ligne « À toi ».

- **Contenu** : niveau 1, les tickets et sous-tickets, flèches de dépendance (`after`, parent), jalons en
  bandes. Un clic sur un ticket déplie son graphe interne : cadrage, questions, étapes de code, relecture,
  fusion (nœuds du pilote).
- **Lecture** : état en direct par nœud (à faire, en cours avec étape n/N et action courante, à toi,
  bloqué, fini), mis à jour sans rechargement ; chemin critique surligné avec l'estimation de fin ; un nœud
  « À toi » ou bloqué grise tout ce qui en dépend ; les tickets prêts sans dépendance ouverte (ce que le
  pilote peut lancer en parallèle) sont signalés.
- **Actions** : clic ouvre la fiche à côté ; répondre à une question ou valider une fusion sur le nœud ;
  tirer une flèche d'un ticket à un autre ajoute une dépendance (30 s pour annuler).
- **Mobile** : liste indentée par dépendances au lieu du dessin.

## 7. Suivi en temps réel, partout

- Chaque ticket, sous-ticket, question et agent publie un état vivant (phase, durée, tokens), poussé par le
  daemon comme la ligne d'activité des sessions (`Pulse`) : « Je cadre… (lecture de 12 fichiers · 18 s) »,
  « 2/3 · relecture », « Fini · vérifié (cargo check, e2e) ».
- Aucun écran ne demande de recharger ; une perte de connexion se rattrape sans trou.
- Battement du pilote en tête du Tableau : « 2 en cadrage · 3 en cours · 1 pour toi » (le budget du jour
  n'apparaît qu'au-delà de 70 %, ADR 0020) ; un clic ouvre le fil d'activité.
- Coût suivi par ticket contre son estimation, affiché ; aucune limite par défaut (ADR 0023). Une pause au
  dépassement ne joue que si la personne a réglé un budget.
- Dérive de périmètre : la carte montre « périmètre modifié » et le diff de la fiche.

## 7 bis. Avancement en pourcentage (cadré le 2026-12-12)

- **Unité** : les critères prouvés. Avancement d'un ticket = critères prouvés / critères de sa fiche ; un
  critère compte quand sa commande de preuve est verte, jamais sur déclaration.
- **Poids** : un ticket pèse son estimation du cadrage (`budget_tokens`, à défaut le nombre d'étapes du
  plan) ; le poids se recale sur le coût réel une fois le ticket livré. Avancement d'un jalon ou d'un projet
  = moyenne des avancements pondérée par ces poids.
- **Inconnu** : un ticket pas encore cadré n'a pas de taille connue ; l'avancement s'affiche en fourchette
  avec la part cadrée, ex. « 42 % (35 à 50 %) · 60 % cadré ». Borne basse : les tickets non cadrés au poids
  du plus gros ticket cadré ; borne haute : au poids du plus petit. Jamais de chiffre précis faux.
- **Affichage** : une barre et un % au niveau du projet, du jalon et du ticket, poussés en direct sans
  rechargement (§ 7). Pas d'estimation de fin, de courbe ni d'alerte de dérive dans ce lot.

## 8. Chantiers

1. Modèle : statuts `framing`, `ready`, champs de fiche, sous-tickets liés ; CLI et API.
2. Cadrage natif et porte (§ 3, § 4), hook pour un skill de cadrage.
3. Questions uniques multi-surfaces (§ 5).
4. Tableau quatre colonnes et ligne « À toi », gestes de décision, carte, fiche, création (§ 2, § 6), TUI et web
   dans le même lot ; réponses par notification et mail (§ 5).
5. Temps réel (§ 7) : états vivants, battement, coût, dérive.
