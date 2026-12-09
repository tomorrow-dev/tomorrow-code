# Design system : état et proposition

Avant : ![Home sombre](captures/accueil-1440.png) ![Home clair](captures/accueil-1440-clair.png)

## Ce qui est bien

- Palette tenue (`web/app/src/styles.css`) : fond `#09090b`, surfaces `#111113`/`#18181b`, texte `#d4d4d8`, accent neutre `#fafafa`,
  teal `--run` pour « en cours », `--ok` `--warn` `--bad` pour les états, `--p1..p3` pour les projets. Clair et sombre sont symétriques.
- Jetons déjà en place : espacements 4/8/12/16/24/32, rayons 4/6/8/10, ombres de menu, de fenêtre et de modale, Inter et JetBrains Mono.
- Les chiffres sont en mono (quotas, tickets, coûts) : lecture rapide, alignement propre.
- Densité d'outil de pilotage : une ligne = une décision, bouton d'action à droite.

## Ce qu'on propose de changer

| Sujet | Avant | Après |
|---|---|---|
| Échelle de texte | 11,5 / 12,5 / 13,5 / 15 / 20 mêlés, capitales grises pour les sections | 4 rôles : titre 20/600, section 15/600, corps 13,5, méta 11,5 `--muted` ; capitales réservées aux en-têtes du rail |
| Surfaces | Cartes dans des cartes (Capacité, Roadmap), bordures de force variable | 2 niveaux : page `--bg`, carte `--surface` bordure `--border` ; relief `--lift` au survol seulement |
| Rayons | 4, 6, 8, 10, 99 selon l'écran | 6 (contrôles), 10 (cartes), pilule pour les puces |
| Couleur | Teal, rose, orange, bleu et ambre sur la même page | Neutre par défaut ; une couleur = un sens (état) ; la couleur de projet reste un point de 8 px |
| Mouvement | Quelques transitions isolées | 120 ms ease-out pour survol et focus, 200 ms pour les panneaux ; `prefers-reduced-motion` respecté |
| Vide | Pages à moitié vides (Roadmap, Objectifs avec 5 cartes) | Largeur de contenu bornée, aide d'une ligne et action principale visibles |
| Home | La carte Comptes écrase « 40 min » sur trois lignes ; une étiquette « Go through them » flotte entre deux groupes | Valeur sur une ligne, étiquette alignée sur le groupe |

Jetons après : `--text-title/section/body/meta`, `--card`, `--radius-ctl`, `--radius-card`, `--dur-fast`, `--dur-panel` ;
les anciens jetons restent en alias le temps de la migration.
