# Garde de finition : ce qu'elle a trouvé

Banc : `pnpm -C web/app e2e:polish` (sonde dans `web/app/e2e/polish.ts`). Chaque page à 1280, 1440, 1920 et 390 px en
français, puis à 1440 px en anglais, sur le faux daemon (scénario `real`, titres de 200 caractères). Rapport
`/tmp/polish/report.json`, captures annotées `/tmp/polish/<page>-<largeur>.png` (rouge = gravité 3, orange = 2).
`--only '^/reglages'` limite un passage aux pages voulues ; `--fail 3` (défaut) échoue sur la gravité 3.
Branchement : `e2e:all` l'appelle en rapport seul (`--fail 4`), la nightly en étape optionnelle. Il devient bloquant
(`--fail 3` dans `e2e:all`, retrait du `if` dans `release/nightly.sh`) quand les pages ci-dessous sont propres.

Premier passage sur `main` : 30 trouvailles de gravité 3, 154 de gravité 2, 722 d'écarts de système (rayons, espacements).

## Corrigé (composants communs)

- Segmenté `.seg` : `nowrap` et `flex: none`. « Autopilote », « Je valide les livraisons », « fast », « safe », « Jour » ne se
  coupent plus en pleine lettre ; « Avancé » (`.pilot-adv > summary`) non plus. Barre du haut de `/code` : les éléments gardent
  leur taille, le chemin du projet et le champ « Ouvrir un fichier » rétrécissent avec ellipsis.
- Rangées champ + boutons : un bouton ou une icône frère d'un `.input` / `.select` prend la hauteur du champ (34 px bureau,
  42 px mobile) ; Travail (`Avancé`, `Ajouter`), Système (`Exclure`), Démarrage (`Proposer`), « Dis-moi » (`form.tell`).
- Contraste : `--faint` passe de `#5c5c66` (3,0:1) à `#85858f` (clair : `#75757f`, au lieu de `#a1a1aa` à 2,5:1).
- Clé brute `session.raw_show` sur la page Livraison (l'espace de noms `session` n'y était pas chargé).
- Backticks affichés dans « Reprendre » (titres de tickets) et dans `sys.push_types`.

## Pour l'agent des Réglages (a09cdcb53a0b37b90)

Fichiers `pages/reglages/*` : non touchés ici.

- Gravité 3, `div.ct > select` et `div.ct > input.input.mono` : champs sans libellé, sans `aria-label`, sans placeholder
  (le choix de l'hôte et la valeur dans les réglages d'un hôte). Il faut un `aria-label` au moins, un placeholder pour la valeur.
- Gravité 3, `div.lb > small` : « null » affiché dans l'aide des raccourcis clavier
  (`Touche → action, par exemple { "ctrl+e": ... }`, la valeur par défaut est rendue telle quelle).
- Gravité 2, `li > span.k` (numéros de la liste) : contraste, corrigé par `--faint` ; à revérifier.
- Gravité 2, `div > p` « Everything is set here. A value set on a project o… » : texte anglais dans l'écran français
  (clé manquante côté `fr`, ou chaîne du daemon).
- Le sélecteur de niveau d'autonomie (`pages/view/PilotSwitch.tsx`, utilisé par le menu de projet et la barre de `/code`) :
  ses libellés ne se coupent plus (règle commune), mais « Je valide les livraisons » reste large ; si le composant est refait,
  garder des segments en `nowrap` et mesurer à 1280 px avec la garde.

## Pour l'agent des questions et décisions

- Accueil et Nouvelle : `article.uy-card > h3` et `span.tx > small` (« Le plus urgent : … ») affichent le titre de la question
  tel que le daemon l'envoie. En anglais, la phrase de la question reste en français : traduire côté daemon ou marquer comme
  donnée de l'utilisateur.
- Les titres de 200 caractères sont coupés avec ellipsis (« Mettre en place le gabarit de l'application avec pnpm, la c… ») :
  voulu, mais le texte intégral doit être lisible au clic ou en `title`.

## Hors périmètre des pages, à traiter ensuite

- Mélange de langues à 1440 px en anglais : ce sont des chaînes produites par le daemon (journal, Système, Capacité :
  « Isolation des sessions et journal en service », « CLAUDE.md dans le préfixe », « instruction trouvée dans une page WebFetch… »)
  et le daemon qui répond en français sans tenir compte de la langue de la page. À corriger dans le daemon, pas dans le web.
- Cibles tactiles < 44 px à 390 px (108 trouvailles) : `.btn.sm` (32 px), `.ib` (28-34 px), pastilles de la barre de `/code`.
  Le mobile n'est pas la cible première ; à reprendre en un lot (`min-height: 44px` sous `@media (pointer: coarse)`).
- Rayons hors échelle (2, 3 et 14 px) et espacements hors de la grille de 4 px (6, 10, 11 px dans `.btn`, `.input`, `.pill`) :
  gravité 1, 700 trouvailles regroupées par sélecteur dans `report.json` ; à ramener sur les jetons avec une passe dédiée.
- Budget CSS : 12,75 Ko sur 14 Ko brotli ; chaque correction doit rester dans ce reste.
