# Banc du skill natif `tmrw`

20 questions posées à `tmrw -p` avec le tmrw local, sans lecture du code (consigne : « réponds avec le skill `tmrw` et ses références, ne lis pas le code de tmrw »). Seuil : 18/20. À rejouer après chaque release.

Format : question | réponse attendue (mots clés) | référence qui la porte.

1. Quel outil publie une maquette que la personne ouvre depuis le client web ? | `Artifact` | SKILL.md
2. Comment poser une question à la personne dans une session du pilote ? | `AskUserQuestion`, elle attend dans « À toi » | SKILL.md
3. Que faire avant de dire qu'on a fini une modification ? | lancer `Verify` et citer son résultat | SKILL.md
4. Quelle commande donne les captures desktop, mobile et sombre d'une page ? | `tmrw capture` | SKILL.md
5. Où vit le backlog d'un projet et quelle commande le gère ? | `.tmrw/backlog/`, `tmrw backlog` | backlog.md
6. Quels sont les états d'un item du backlog ? | proposed, framing, ready, todo, doing, test, done, blocked | backlog.md
7. Quel code de sortie d'un hook bloque l'action ? | 2 (stderr = raison) | hooks.md
8. Où sont les réglages de projet de tmrw ? | `.tmrw/tmrw.jsonc` | settings.md
9. Que fait `skillOverrides` ? | règle l'affichage d'un skill par son nom (on, name-only, user-invocable-only, off) | settings.md
10. Quelles valeurs prend `tomorrow.role` d'un agent ? | `reviewer` ou `security` | tomorrow-fields.md
11. Comment commence le rapport d'un agent de revue ? | `VERDICT: ok` ou `VERDICT: block` | tomorrow-fields.md
12. Que liste `tomorrow.untrusted_ran` ? | ce que le dossier exécute sans approbation (hooks, MCP, etc.) | tomorrow-fields.md
13. À partir de quel seuil le pilote ralentit-il selon la fenêtre de 7 jours ? | 85 % (pause à 95 %) | accounts-quotas.md
14. Quelle commande montre ce que chaque skill coûte en contexte ? | `/skill-doctor` | skill-doctor.md
15. Quelle commande montre ce qui remplit la fenêtre de contexte ? | `/context` | context-cost-compaction.md
16. Quel outil charge les outils différés ? | `ToolSearch` | SKILL.md
17. Comment exécuter un script d'agents en parallèle ? | `tmrw workflow` | workflows.md
18. Comment ajouter un serveur MCP ? | `tmrw mcp add` | mcp.md
19. Quelle commande imprime le schéma OpenAPI de l'API ? | `tmrw api openapi` | web-api.md
20. Où est écrit le niveau d'autonomie d'un projet ? | `level` du fichier utilisateur, jamais d'un dépôt | pilot-autonomy.md
