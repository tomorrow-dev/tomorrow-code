---
id: tagn
title: "A2. Corrections de l'audit (`docs/internal/audit-web-2026-12.md`) : P0 A1-001 corrigé (`0e1586d0`), P1 A1-005 à A1-007 corrigés (`6757ce1d`, `0228e784`, `1dd4c284`), A1-002 à A1-004 prêts dans slot-4 (push à autoriser) ; restes : une session au repos passe en `Done` (risque de push « fin » à chaque tour), `Project.slots` toujours 0, `?p=` par nom court dans `shell/scope.ts`, cause d'un fil de sous-agent vide (A1-003), raison de « Go » sur la ligne du TUI (A1-002), `tmrw update` à la main ne redémarre pas le daemon (le web servi reste l'ancien jusqu'à `tmrw daemon restart`) ; A1-008 et suivants (P2, P3) à cadrer ; puis une passe de l'audit sur le web réel (Web Push, flotte, bascule de compte, PWA, hors ligne) avec un build qui embarque le front."
status: done
milestone: phase-2-fin-de-t1-t2-et
rank: zzzzzzzzzzzzzzzzzzzzn
---
Section: Charge cognitive et usage intensif (décision du 2026-12-06)

Preuve (2026-12-09) : `pnpm -C web/app e2e:real` sur un daemon réel isolé (build `--features web`) : « ok (console, débordement, hors ligne, premier rendu) ». Commits : `3b060589` (422 à l'ouverture d'une session finie), `c5e51032` (`/api/system` bloquait le runtime 2 s), `b7f7e538` (401 de la page d'appairage), `4e8926c3` (bandeau hors ligne).
