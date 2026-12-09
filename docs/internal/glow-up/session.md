# Écran : chat / session

Avant : ![session bureau](captures/session-1440.png) ![session clair](captures/session-1440-clair.png) ![session mobile](captures/session-375.png)

## Ce qui est bien

- Le fil se lit comme un document : message, raisonnement replié, outils sur une ligne (`Edit … +8 −3`), puis le bilan en tableau et code.
- Le rail droit donne l'essentiel d'un coup : todos, équipe de sous-agents, fichiers changés, contexte (carte des tours), épingles, coût.
- « Interrupt » et la saisie sont toujours au même endroit ; modèle et effort sont lisibles sous la saisie.

## Ce qu'on propose de changer

1. **Colonne de lecture 720 px** centrée, avec 24 px d'air au-dessus du premier message.
2. **Rail droit replié par défaut** sous 1600 px, ouvert par le bouton existant ; ses sections deviennent des cartes repliables avec compteur.
3. **Lignes d'outils** : icône d'outil, nom en `--muted`, cible en mono, delta à droite ; l'étape en cours a un fin liseré teal à gauche.
4. **Saisie** : cadre à bord doux, fondu de 16 px sur le fil au lieu d'une coupe nette, « 3 other sessions waiting for you » en pastille à droite.
5. **Mobile** : « TEAM 4 done » devient une pastille au-dessus de la saisie ; la saisie tient sur une ligne, extensible, au lieu de prendre le tiers de l'écran.
6. Défauts vus : le tableau est coupé par la saisie sans fondu ; les `not verified` ambre dans les todos crient plus fort que les todos (les passer en `--faint`).

Après (schéma) :

```
┌ rail ┬──────── fil 720 px ────────┬ ⟨replié⟩ ┐
│      │ titre · état · Interrupt   │ ◧        │
│      │ ▌ message (surface)        │          │
│      │   ▸ raisonnement 14 s      │          │
│      │   ▌ Edit wire.rs  +8 −3    │          │
│      │   bilan : tableau, code    │          │
│      │ ░░ fondu ░░░░░░░░░░░░░░░░░ │          │
│      │ [ saisie …………… ↑ ] ⟨3 en attente⟩ │     │
└──────┴────────────────────────────┴──────────┘
```
