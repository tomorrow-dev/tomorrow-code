# Matin du 2026-12-09

Synthèse de la nuit (114 commits sur `main` depuis le 2026-12-08 20 h). Dernière passe à 02 h 51 : aucun commit des autres agents depuis 02 h 09, a-trancher.md inchangé.

## 1. Livré

- **Pilotage et backlog** : moteur `.tmrw/backlog` (`dde4fbcc`, `df2ec3ef`, `1aaff84d`), fusion seule seulement avec preuves exécutées (`066b9ecf`), journal de productivité et concurrence adaptative (`d1d67da0`, `22cf9cc8`), nœud PR en script de workflow (`9f0ef334`), workflows `--bg` en nœuds `adhoc` (`d0c54786`), jeton de builds lourds, 2 à la fois (`a98f8a77`), jalon qui dépasse son appétit signalé (`e9414470`), backlog de tomorrow-code importé (`16272fe8`).
- **Web, accueil et décisions** : carte « résumé du jour » (`ac00d642`), écran de décision mobile OK / Autre choix / Plus tard (`e809c295`), barre « Dis-moi » (`cd8b3684`), navigation réduite à Accueil, Roadmap, Réglages (`31706da0`), roadmap proposée depuis le dépôt (`5cc949a3`), captures avant/après sur la carte d'élément (`17e2cc45`).
- **Passerelle et intégrations** : Telegram avec cartes de décision (`0c63d901`, test `ed379d5d`), connecteurs de tickets cmd / GitHub Projects / Linear / Jira (`de5ac5c8`, `013ea230`), ressources MCP (`5b48fd8b`), `/model auto` (`f4234c07`), `tmrw update` relance le daemon (`445a568f`).
- **Parité TUI → web** : permissions avec règle éditée (`e0e70ac4`), commandes du composeur (`3a1530c5`), `/memory`, `/context` pleine page (`35933ebd`), `/skills` (`4b18173b`), statut de hook (`0f6285cc`) ; matrice à 414 faites, 1 à faire.
- **Audit A1** : A1-008, 011, 014 à 016, 018, 019, 022, 024, 027, 031 à 035, 037 à 040 corrigés (`af2e9f81`, `8ccd1956`, `b6410558`, `69a1ec35`).
- **Garde et mesure** : bancs web `e2e:all`, `e2e:errors`, ports libres (`48b94bac`, `0b8c785e`), temps de l'écran TUI dans `bench/perf.sh` (`ba8589a3`), correctifs clippy (`80ca2a88`).

## 2. Reste ouvert

- Connecteurs de tickets : essai réel impossible sans jetons.
- Extension VS Code (dernière ligne de la matrice) : demande un essai humain.
- P1 / glow-up : validation du design system par une personne.
- P12, vitesse perçue mesurée, B1, matrice à 100 % : lots non découpés ou 3 jours de garde verte à attendre.
- A1-009, 010, 017, 020, 023, 025, 026, 012 : voir décisions ci-dessous ou passe sur le web réel.
- 9 tâches Rust du corpus (#182) : hôte `build-host` injoignable.
- Disque : `/` presque plein, `slot-3/target` à 15 Go ; `sya-dev-01` injoignable (ssh).

## 3. Décisions pour toi (par impact)

1. **D4a, défaut de fusion** : garde-t-on `fast` (fusion seule au vert) ou passe-t-on à « Fusionner / Renvoyer » par défaut ? Reco : suivre D4a, défaut `safe`, proposition de fusion seule au dixième succès. Si oui : le comportement de tous les projets existants change, puis compteur par projet et entrée d'inbox à construire.
2. **P17, bascule du backlog** : `.tmrw/backlog` seule source ? Reco : oui après les lots en cours, `docs/backlog.md` en archive lecture seule. Si oui : plus aucun cochage dans `docs/backlog.md`, le Kanban fait foi.
3. **Disque** : `cargo clean` dans slot-3 ? Reco : oui. Si oui : 15 Go libérés, builds suivants à froid.
4. **B1, ligne VS Code** : attendre un essai (5 min) plutôt que passer à `fait` sur le seul wrapper testé. Si oui : tu essaies, la ligne passe à `fait` et la bascule B1 est proposée dans l'inbox.
5. **SDK** : publier `@tmrw/sdk` et `tmrw_sdk` à la bascule B1 ? Reco : oui, version alignée sur `tmrw`, org `tomorrow-dev`. Si oui : tu fournis comptes et jetons npm / PyPI.
6. **P8, contrôle après fusion** : réglage `delivery.check` par projet et URL `delivery.preview` ? Reco : oui, défaut vide. Si oui : réglages ajoutés, rollback automatique possible sur `main` cassé.
7. **A1-025 / 026, démarrage lent du web** : ouvrir le port d'abord avec 503 « démarrage » ? Reco : oui, mesurer avec `bench/perf.sh` avant tout chiffre. Si oui : changement du démarrage du daemon et reprise côté PWA.
8. **P9, « Annuler » une décision déjà appliquée** : enregistrer l'inverse des actions réversibles ? Reco : oui. Si oui : un inverse stocké par décision réversible, exécuté à l'annulation.
9. **A1-023, installation du service** : proposer pour tout daemon sans service, une fois par appareil, refusable ? Reco : oui. Si oui : invite au premier lancement manuel.
10. **A1-036, suggestions de la Vue** : aucune suggestion tant que l'instance est vide ? Reco : oui. Si oui : rien à changer (déjà le cas dans le code).
11. **A1-017, bandeau « Hors ligne »** : refaire la passe sur le web réel avant de toucher. Si oui : aucune modification tant que le bandeau ne revient pas.
12. **Temps gagné par élément** : max(30 min, 6 × délai machine), à confirmer. Si oui : la carte du jour affiche ce chiffre.

## 4. Risques connus

- Garde réduite à `cargo check` : ni fmt, ni clippy, ni tests sur les derniers commits ; la garde complète passe toutes les 3 h (nightly).
- Tests non relancés après rebase par les agents parallèles ; `web_bindings` et `pnpm -C web/app check` à confirmer sur `main`.
- Aucun essai de bout en bout sur : web réel avec front (A1-017), VS Code, vraies API de tickets, hôte Rust distant, Telegram réel (seulement un faux serveur).
- Disque presque plein : un build ou un banc peut échouer pour cette seule raison.
