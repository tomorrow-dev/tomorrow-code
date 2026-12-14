---
id: ccuc
title: "Bac à sable : les fichiers vides des montages /dev/null restent quand le processus meurt"
status: done
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzznn
---
Les chemins protégés absents (.bashrc, .mcp.json…) reçoivent un fichier vide que bwrap crée sur l'hôte pour y monter /dev/null (b1c054152). Stubs::drop (crates/tmrw-sandbox/src/mounts.rs) les retire quand le Run tombe, mais si le processus de tmrw meurt pendant la commande (redémarrage du daemon, SIGKILL, process::exit), bwrap meurt avec lui (--die-with-parent) et aucun Drop ne passe : les fichiers vides restent dans le projet, et le plan suivant les prend pour les stubs d'une commande concurrente. Correction : chaque Run liste ses stubs dans le dossier d'exécution du bac à sable, qui note le pid de son processus ; au démarrage d'un bac à sable, sweep retire les stubs encore vides et le dossier des processus morts.