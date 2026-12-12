---
id: 6muh
title: "Un redémarrage volontaire n'est pas un plantage"
status: todo
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
Au redémarrage du daemon, le pilote a compté 6 tâches en cours comme crash loop ; jqlw est passé bloqué (« stopped after 30 failed attempts »). Un SIGTERM de service ne doit pas compter, ni bloquer. Débloquer jqlw sur le VPS.