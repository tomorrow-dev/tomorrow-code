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
| Grosse fonctionnalité | Ticket dans À cadrer | Cadrage avec toi (fil ou « cadrage à deux »), puis Prêt sur ta validation. |
| Retouche évidente | Ticket dans À cadrer | Fiche sans décision ouverte ni validation demandée : Prêt, En cours, Fini, sans toi. |
| Planification du lundi | Idées et À cadrer | Promouvoir, valider des fiches, voir ce que Prêt lancera. |

## 2. Colonnes et statuts

| Colonne | Statut fichier | Entrée | Sortie |
|---|---|---|---|
| Idées | `proposed` | la personne | la personne (promotion) |
| À cadrer | `framing` (nouveau) | la personne, à la création ou par promotion ; un bug signalé | la fiche complète (§ 3) |
| Prêt | `ready` (nouveau) | le harnais, selon la porte (§ 3) | le pilote, dans la limite en cours (spec 4 § 1.4) |
| En cours | `doing`, `blocked` | le pilote | le pilote |
| À toi | `test`, et toute question bloquante | le pilote | la personne |
| Fini | `done` | le pilote, preuve verte | — |

Les colonnes vides se replient. Les statuts existants gardent leur sens ; le format reste rétrocompatible.

## 3. Cadrage et porte

- Dès qu'un ticket entre dans À cadrer, le pilote lance un agent de cadrage en lecture seule (modèle et effort
  du rôle planificateur ; cache partagé avec les tickets voisins).
- La fiche (§ 4) est écrite dans le ticket et éditable en place ; une modification relance le cadrage sur la
  partie touchée.
- **Porte, appliquée par le harnais sans juger de la taille** : aucune décision ouverte et
  `review: false` → Prêt automatiquement ; sinon le ticket reste dans À cadrer et ses questions sont posées.
- **Silence** : une décision `reversible: true` prend sa recommandation après le délai du projet (2 h par défaut),
  écrite dans la fiche ; une décision irréversible, produit, de production ou de données attend toujours.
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

## 5. Questions : une seule, visible partout

Une question vit dans le fil du ticket, apparaît dans la session concernée et dans « Ce qui attend ta décision ».
Y répondre à un endroit la règle partout (même mécanisme que les questions des sessions). Options en boutons,
recommandée présélectionnée, réponse libre acceptée ; `1`/`2`/`3`, `Entrée`, `J`/`K` au clavier ; « tout valider
avec les recommandations » sur un lot.

## 6. Ticket, carte, création

- **Création** : un titre suffit (barre du Tableau, `tmrw t "…"`, Cmd-K, mobile avec dictée, capture collée) ;
  formulaire complet optionnel (description, priorité, étiquettes, jalon, parent). Le cadrage préremplit les
  champs vides.
- **Ticket ouvert** : fiche en tête, sous-tickets, fil (questions, réponses, avancement, livraison), lien vers la
  ou les sessions (l'atelier : outils, diffs, logs). Le ticket est la source de vérité.
- **Carte** : titre, ligne d'état vivante, pastilles (priorité, « À toi », coût), avancement des sous-tickets ;
  le reste au survol.

## 7. Suivi en temps réel, partout

- Chaque ticket, sous-ticket, question et agent publie un état vivant (phase, durée, tokens), poussé par le
  daemon comme la ligne d'activité des sessions (`Pulse`) : « Je cadre… (lecture de 12 fichiers · 18 s) »,
  « 2/3 · relecture », « Fini · vérifié (cargo check, e2e) ».
- Aucun écran ne demande de recharger ; une perte de connexion se rattrape sans trou.
- Battement du pilote en tête du Tableau : « 2 en cadrage · 3 en cours · 1 attend ta décision · budget du jour
  38 % » ; un clic ouvre le fil d'activité.
- Coût suivi par ticket contre son estimation ; dépassement de 50 % : la partie touchée se met en pause et pose
  une question (continuer ou recadrer).
- Dérive de périmètre : la carte montre « périmètre modifié » et le diff de la fiche.
- Livraison : ce qui a changé, la preuve, un lien pour essayer ; avant/après pour ce qui demande un œil humain.

## 8. Chantiers

1. Modèle : statuts `framing`, `ready`, champs de fiche, sous-tickets liés ; CLI et API.
2. Cadrage natif et porte (§ 3, § 4), hook pour un skill de cadrage.
3. Questions uniques multi-surfaces (§ 5).
4. Tableau six colonnes, carte, création rapide et formulaire (§ 6), TUI et web dans le même lot.
5. Temps réel (§ 7) : états vivants, battement, coût, dérive.
