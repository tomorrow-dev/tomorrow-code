# Latence du streaming (vss5)

Mesure du 2026-12-12, `claude-sonnet-5-5`, effort par défaut, prompt « explique en 3 phrases ce que fait
crates/tmrw-core », binaire de debug de `main` (b35fbde29, réflexion adaptative déjà en `display: "summarized"`),
sondes `TMRW_STREAM_PROBE`, `tmrw -p`. 5 essais tmrw, 2 essais de contrôle Claude Code (`claude -p`, stream-json).

## Par étage (tmrw, 5 essais)

| Étage | médiane | p90 | Note |
|---|---|---|---|
| Turn → Ready (1re requête) | 385 ms | 497 ms | routage, hooks, contexte |
| Ready → Sent | 4 ms | 15 ms | 27 mesures |
| Tool → Ready | 0 ms | 24 ms | 12 mesures |
| Sent → 1er octet réseau | 0,94 s | 3,2 s | 22 mesures ; les longs sont des étapes qui réfléchissent avant de répondre |
| 1er delta (TTFT) | 4,5 s | 9,4 s | 2,1 s quand le modèle répond sans outil |
| Réponse affichée (fin du tour principal) | 4,6 s | 9,4 s | |
| Total du processus | 11,2 s | 16,4 s | dont 6 à 12 s de relecteurs froids |

`thinking_delta` : présents dans 4 essais sur 5 (6 à 14 deltas) ; le 5e n'a pas réfléchi. Le correctif
`display: "summarized"` fonctionne.

## Comparaison Claude Code

| | 1er delta | Total |
|---|---|---|
| Claude Code, mesure précédente (médiane) | 8,2 s | 12,5 s |
| Claude Code, 2 contrôles du jour | 6,3 s / 4,6 s | 10,0 s / 7,3 s |
| tmrw 0.1.14, mesure précédente (1 essai) | 11,1 s | 84 s |
| tmrw `main` (médiane) | 4,5 s | 11,2 s |

## Le trou après l'outil

Tool → Ready → Sent coûte moins de 25 ms : le cœur et le provider ne retiennent rien. Après le dernier outil, le
seul trou est côté serveur (Sent → 1er octet, jusqu'à 4,8 s quand le modèle réfléchit avant d'écrire).

Le silence long venait d'ailleurs : quand le tour principal finit après avoir appelé un outil, même `Read` ou `Grep`,
`cold_review` (`crates/tmrw-core/src/delivery.rs`) lance les agents de rôle `reviewer` sur le diff. Ce fork fait
son propre tour (git, lecture, 2 à 3 appels au modèle), soit 6 à 12 s ici, sans aucun delta pour la session
principale. Dans un essai, le relecteur a répondu `VERDICT: ok` dans une forme que `approves` n'a pas reconnue :
le modèle a été renvoyé au travail et a rédigé un paragraphe de plus (« Il n'y a rien à corriger »).
Les 72 s sans octet de la mesure 0.1.14 correspondent à ce relecteur (outils locaux d'un fork, sans réseau pour la
session principale) : c'est une inférence, le banc de l'époque n'avait pas les sondes d'étage.

## Goulots, classés par gain

1. **Relecteurs froids après un tour en lecture seule** : 6 à 12 s par tour, plus un appel au modèle quand le verdict
   est mal lu. Corrigé : la relecture ne part que si un outil qui peut écrire a tourné (ni `concurrent`, ou un outil
   sans borne : sous-agent, workflow) ; `approves` accepte le verdict entouré de Markdown (`**VERDICT: ok**`).
2. **Sent → 1er octet** : 0,6 à 4,8 s, côté API (réflexion). Hors de portée de tmrw.
3. **Turn → Ready** : 0,4 s avant la première requête. Faible ; à revoir seulement si l'on vise < 2 s de TTFT.

À refaire : la mesure après le correctif (un seul build autorisé dans ce lot) ; attendu, le total rejoint le TTFT
de la réponse, environ 4,6 s en médiane.
