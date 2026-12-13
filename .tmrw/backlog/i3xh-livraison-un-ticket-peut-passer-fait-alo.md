---
id: i3xh
title: "Livraison : un ticket peut passer « fait » alors qu'une étape en échec n'est pas sur main"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzu
---
last_pr (crates/tmrw/src/daemon/autonomy.rs) ignore les étapes en échec dont l'id est plus petit, pour laisser passer les tentatives remplacées : il faut distinguer une tentative remplacée d'une étape abandonnée, sinon « jamais done sans code sur main » est violé. Rapport vpqs, 2026-12-13.