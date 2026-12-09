# Écran : usage (Capacité)

Avant : ![capacité bureau](captures/capacite-1440.png) ![capacité mobile](captures/capacite-375.png)

## Ce qui est bien

- La question est posée en tête (« What your accounts can still carry »), puis la réponse : alerte, synthèse, un bloc par compte.
- Les trois formes de quota sont gérées : fenêtres 5 h et 7 j (Anthropic), dépense mensuelle avec arrêt automatique (API), requêtes par jour (Gemini).
- Le graphe 7 jours met le jour en cours en teal : le rythme se voit sans légende.
- Le bandeau ambre avec « Switch now » transforme le constat en action.

## Ce qu'on propose de changer

1. **Un chiffre en grand** : « 41 % de la semaine utilisés, fin prévue à 78 % » en tête, au lieu d'une phrase de trente mots.
2. **Défauts d'abord** : `**perso**` s'affiche tel quel (le gras n'est pas rendu) et la phrase finit par « on . » (date vide).
3. **Une carte par compte, même gabarit** : nom et plan, deux jauges (5 h, 7 j) avec repère de prévision, puis graphe ; les comptes API et Gemini gardent une jauge mais la même hauteur.
4. **Graphe** : barres arrondies, valeur au survol, ligne de plafond en pointillé ; jours en `--faint`.
5. **Couleur** : ambre au-delà de 80 %, rouge au-delà de 95 %, sinon neutre (aujourd'hui l'ambre, le blanc, le teal et le vert des durées se mêlent).
6. **Par projet** : tableau trié (barre, part, objectif principal) sous les comptes ; sur mobile, une ligne par projet.

Après (schéma) :

```
Capacité                          [Ordre et bascule] [Ajouter un compte]
41 %  de la semaine · fin prévue 78 % · perso pleine samedi
⚠ perso 87 % (5 h) · bascule auto sur pro à 85 %            [Basculer]
┌ perso · Max 20× ───────┐ ┌ pro · Max 5× ────────────┐
│ 5 h  ▰▰▰▰▰▰▰▰▱▱  87 %  │ │ 5 h  ▰▰▱▱▱▱▱▱▱▱  23 %    │
│ 7 j  ▰▰▰▰▰▱▱▱▱▱  58 %  │ │ 7 j  ▰▰▰▱▱▱▱▱▱▱  31 %    │
│ ▁▃▂▅▄▆█  58 % semaine  │ │ ▃▄▁▁▅▃█                  │
└────────────────────────┘ └──────────────────────────┘
Par projet · 7 jours   tmrw-code ▰▰▰▰▰▱▱ 46 %  Tranche 2 · Bloc perf
```
