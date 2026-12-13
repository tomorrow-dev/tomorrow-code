---
id: 0025
title: "Skills : routage local par tour, noyau injecté, sources resserrées"
status: accepted
paths: ["crates/tmrw-tools/src/skill/**", "crates/tmrw-core/src/autonomy/method.rs", "crates/tmrw/src/session/**"]
---

## Context

La gestion des skills reprend le modèle de Claude Code :

- une liste nom + description, non différée, est envoyée dans la spec de l'outil `Skill` à chaque requête et
  dans chaque sous-agent (`tmrw-tools/src/skill/tool.rs:166-178`). Le plafond est d'environ 2k tokens ;
- les 21 skills intégrés en occupent à eux seuls environ 7,3 Ko sur 8 ;
- en cas de débordement, la coupe est uniforme (`skill/mod.rs:85-90`), sans priorité ;
- c'est le modèle seul qui décide d'invoquer un skill. `paths` rend un skill disponible, il ne le charge pas
  (`skill/arrivals.rs:152`) ;
- le pilot ajoute seulement « run the skill /Y » (`tmrw-core/src/autonomy/method.rs:94`). Cela coûte un tour
  de plus, et rien ne vérifie que le skill a été appelé ;
- le corps complet entre dans l'historique, et les rappels « also available » sont réannoncés après chaque
  compaction ;
- la liste agrège par défaut `~/.claude`, `~/.codex`, opencode, `.agents` et les plugins.

Résultat : il faut taper des commandes pour obtenir la bonne méthode, et le contexte paie pour des skills
inutiles. Le critère retenu est l'efficacité, c'est-à-dire produire plus vite une qualité professionnelle sans
coût de contexte. tomorrow-skills passe en parallèle à des hubs de domaine auto-déclenchés, avec des références
à la demande (ADR 0038 de tomorrow-skills).

## Decision

- **Routeur local par tour, sans LLM** : avant chaque tour, un score combine la similarité entre le message
  et la description du skill (embeddings locaux, avec repli lexical BM25), les correspondances `paths` sur les
  fichiers touchés, la phase du pilot, le projet et l'usage passé (`skill_invocations`). Les 0 à 3 skills au-
  dessus du seuil sont proposés dans un rappel unique et court. Ce rappel n'est pas répété s'ils sont déjà
  chargés.
- **Index court dans la spec** : la description de l'outil `Skill` ne liste plus que les noms, groupés par
  domaine, plus une phrase par hub. Elle reste stable, donc le cache est préservé. Les descriptions longues ne
  servent qu'au routeur.
- **Noyau injecté** : au-dessus d'un seuil haut, ou pour la skill associée à la phase par `tomorrow.method`,
  tmrw injecte lui-même le noyau du skill (section balisée ou `core.md` : règles et checklist de fini). Il ne le
  fait qu'une fois par session ou par compaction. Les références restent lues à la demande via un index de
  fichiers listé dans le noyau. Le corps complet ne vient que sur un appel explicite.
- **Sources par défaut** : les hubs tomorrow-skills, les skills du projet et ceux que la personne a mis dans
  `~/.claude` (compatibilité avec Claude Code). `~/.codex`, opencode et les skills intégrés passent en opt-in
  (`skillSources`). Les skills intégrés que les hubs couvrent sont retirés.
- **Score du routeur** : lexical d'abord (BM25 + `paths` + phase + usage passé), sans modèle à télécharger. Les
  embeddings locaux ne viennent que si la mesure montre une précision insuffisante.
- **Installation** : tmrw n'embarque pas les hubs. Le premier lancement et `tmrw doctor` détectent leur absence
  ou une version en retard et proposent l'installation ou la mise à jour en un geste. Le pilote résout le skill
  d'une phase par capacité (hub installé), jamais par un nom figé.
- **Skill natif `tmrw`** : il devient le seul point d'entrée qui permet à l'agent de connaître tmrw lui-même.
  - Son noyau, d'environ 80 lignes, donne la carte des capacités et dit quand utiliser quoi.
  - Une référence par sous-système est lue à la demande : sessions et sous-agents, pilot et autonomie,
    backlog, roadmap, workflows, hooks, réglages et `skillOverrides`, champs `tomorrow.*`, contexte, coût et
    compaction, comptes et quotas, MCP, sandbox et politique, Tomorrow Source, web et API `/api/v1`, mémoire,
    `/skill-doctor`.
  - Les parties factuelles (CLI, outils, réglages, champs, API) sont générées au build depuis le code et le
    `--help`. Un test échoue sur toute dérive. Le « quand et pourquoi » reste écrit à la main.
  - Les skills intégrés `backlog` et `roadmap` deviennent des références de `tmrw`.
- **Mesure** : la fiche d'élément et `/skill-doctor` enregistrent pour chaque proposition si elle a été
  chargée, si elle a été utilisée et les tokens consommés. Le seuil se règle sur ces données.

## Consequences

- Plus besoin de commandes pour obtenir la méthode. Le coût fixe par requête passe d'environ 2k tokens à
  quelques centaines.
- Dépend du format noyau + références de tomorrow-skills, qui doit déclarer ce noyau.
- Un routeur trop permissif pollue, un routeur trop strict rate des skills. D'où le seuil mesuré et le plafond
  de 3.

## Décisions du 2026-12-13

ADR acceptée et dégelée en entier pendant la stabilisation. Sources : `~/.claude` reste lu par défaut. Routeur :
BM25 d'abord. tomorrow-skills proposé à l'installation, pas embarqué. Items : rtpj, w5wv, d32f, nty3, m6xm,
axyf, routeur et installation.
