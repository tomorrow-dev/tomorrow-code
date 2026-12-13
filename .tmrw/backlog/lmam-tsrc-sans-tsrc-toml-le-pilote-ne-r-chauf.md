---
id: lmam
title: "tsrc : sans tsrc.toml, le pilote ne réchauffe rien"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
---
WarmSeed::of -> WarmCache::layers lit tsrc_config::Config::load(racine) sur disque ; sans tsrc.toml, aucune couche. Proposal::write_if_absent n'est appelé que par TsrcWorkspace::create (sous-agent isolé), jamais par le pilote : brained (pnpm-lock.yaml) et textstat (Cargo.lock) n'ont aucune couche chaude malgré le réglage. Utiliser la détection de tsrc (Build::detect sur les lockfiles du commit) ou la proposition en mémoire, sans exiger un fichier ; et quand la proposition est écrite, elle laisse un fichier non suivi dans le checkout de l'utilisateur.