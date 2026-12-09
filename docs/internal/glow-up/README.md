# Maquettes premium (`glow-up`) : à valider

Captures du web réel (front construit, client Vite sur le faux daemon `default` de `web/app/dev`, Chrome sans tête via `web/app/e2e/shots.ts`),
sombre, 1440 px (bureau) et 375 px (mobile). Aucun code produit n'est changé. `captures/` : 11 PNG, 0,45 Mo.
Une fiche par écran : [session](session.md), [objectifs et Roadmap](objectifs-roadmap.md), [usage (Capacité)](usage.md) ; le design system est dans [design-system.md](design-system.md).

## Récapitulatif à valider (une page)

Constat : la base est saine (sombre sobre, un accent teal, trois couleurs d'état, rythme de 4 px, mono pour les chiffres).
Ce qui fait « brut » n'est pas le style mais cinq défauts de finition qui se répètent d'un écran à l'autre.

| # | Proposition | Écrans | Effort |
|---|---|---|---|
| 1 | **Une échelle typographique unique** (titre 20, section 15, corps 13,5, méta 11,5) et fin des étiquettes en capitales grises mélangées aux titres | tous | S |
| 2 | **Surfaces à deux niveaux** (page, carte) avec bordure 1 px et des rayons fixes ; supprimer les cartes dans les cartes | objectifs, usage, Home | S |
| 3 | **Les états portent la couleur, le reste est neutre** : barres de progression neutres, teal seulement pour « en cours », vert pour livré, ambre pour risque, rouge pour bloqué | objectifs, usage | S |
| 4 | **Roadmap en vraie frise** (colonnes Now/Next/Later pleine hauteur, cartes plus denses, trimestres en option) au lieu de trois cartes isolées dans une page vide | Roadmap | M |
| 5 | **Session : colonne de lecture de 720 px**, rail droit replié par défaut, saisie sans bord haut dur, « autres sessions en attente » en pastille | session | M |
| 6 | **Usage : un chiffre en grand** (part de la semaine, fin prévue) puis une carte par compte au même gabarit, barres 7 jours avec valeur au survol | usage | M |
| 7 | **Mobile : même hiérarchie**, cibles ≥ 44 px, filtres sur une ligne défilante | tous | S |
| 8 | **Défauts à corriger avant toute refonte** : texte `**perso**` non rendu et date vide dans le récapitulatif d'usage ; « 40 min » qui passe à la ligne dans la carte Comptes de Home ; mélange français/anglais dans les données de démonstration | usage, Home | S |

À décider : (a) accepter 1 à 3 et 8 tels quels (petits, sans risque) ; (b) pour 4 à 7, valider le schéma de la fiche avant de produire ;
(c) clair ou sombre par défaut pour les captures publiques. Rien n'est produit tant que ce n'est pas validé.
