# Usage et quotas

Fichiers : `usage.html / usage.fr.html`

**À quoi il sert.** Répondre à une seule question : combien me reste-t-il ?

**Montré par défaut.** Un chiffre en grand (« 68 % de ta semaine reste disponible »), la date de renouvellement en jours, une jauge, une alerte d'une phrase avec un bouton (« À ce rythme, tu seras à court jeudi » / Ralentir), puis la répartition par projet et les 7 derniers jours.

**Caché.** Le détail par modèle (jetons, coût, limites) sous « Détail par modèle ».

**Mots (EN / FR).**
- of your week is left / de ta semaine reste disponible
- Where it went / Où c'est parti
- Slow me down / Ralentir
- Sign in again / Se reconnecter

**Interactions.** Ralentir bascule vers un modèle plus léger pour la suite. La jauge change de couleur (vert, ambre sous 20 %, rouge sous 5 %) et le chiffre garde toujours son texte, jamais la couleur seule.

**Mesuré (contrôles visibles).** Bureau : 1 bouton d'alerte + Détail = 2 ; mobile : 2.

**États maquettés.** normal ; empty (rien utilisé) ; loading ; error (connexion expirée, bouton Se reconnecter) ; long (nom de projet très long).
