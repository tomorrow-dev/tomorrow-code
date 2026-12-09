# Écran : objectifs et Roadmap

Avant : ![objectifs bureau](captures/objectifs-1440.png) ![roadmap bureau](captures/roadmap-1440.png) ![objectifs mobile](captures/objectifs-375.png) ![roadmap mobile](captures/roadmap-375.png)

## Ce qui est bien

- Objectifs : une carte = un objectif, état en toutes lettres (« blocked », « at risk », « on track »), progression en tickets, prévision et cible.
  La phrase de synthèse (« 3 on track, 1 at risk, 1 blocked ») dit où regarder.
- Le réglage manuel / auto / nuit est sur la carte, au bon endroit.
- Roadmap : Now / Next / Later est le bon modèle ; l'appétit en jours est un bon signal.

## Ce qu'on propose de changer

1. **Barres de progression neutres** : le liseré et le fond de la carte (rouge, ambre) portent l'état ; la barre devient `--fill` sur `--surface-2`,
   avec la prévision matérialisée par un tiret (prévu contre cible).
2. **Carte plus sobre** : projet en point et nom en haut, titre sur deux lignes au plus, une seule ligne d'état
   (`at risk · 14/22 · fin 24 déc, cible 20 déc`), l'alerte (« 3 questions de cadrage ») dans un pied de carte séparé.
3. **Roadmap en frise** : trois colonnes pleine hauteur, cartes de 56 px, date et appétit alignés à droite ; l'espace restant sert un onglet
   « Trimestres » (cases par mois, objectif en barre) plutôt que le vide.
4. **Un seul contrôle** Cartes / Calendrier / Frise, objectifs et Roadmap partageant la même carte.
5. Défaut vu : le pied « 1 project without a source of tickets » est grisé comme désactivé alors qu'il appelle une action : ligne d'aide avec bouton « Connecter ».
6. Mobile : filtres de projet sur une seule ligne défilante ; « Active / All » à droite du titre.

Après (schéma) :

```
Objectifs   5 · 10 tickets / semaine         [Cartes|Calendrier|Frise] [Nouvel objectif]
● tmrw  ● sycode  ● lowpoly                                          (Actifs | Tous)
3 en bonne voie · 1 à risque · 1 bloqué : ce qui va mal d'abord
┌ ● tmrw-code ─ manuel ○ ┐ ┌ ● tmrw-code ─ auto ● ──┐
│ Tranche 4 : daemon…    │ │ Tranche 2 : journal…   │
│ ▰▰▱▱▱▱▱▱▱▱ ┆           │ │ ▰▰▰▰▰▰▰▱▱▱ ┆           │
│ bloqué · 2/17 · cible 30│ │ à risque · 14/22       │
│ ⚠ 3 questions de cadrage│ │ ⚡ gemini sur les tests │
└────────────────────────┘ └────────────────────────┘
```
