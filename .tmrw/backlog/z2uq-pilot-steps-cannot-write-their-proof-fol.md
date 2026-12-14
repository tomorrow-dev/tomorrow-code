---
id: z2uq
title: "Pilot steps cannot write their proof folder from Bash: .tmrw is read-only in the sandbox"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzun
---
On the VPS (ol55 steps 2243 and 2247) 'mkdir .tmrw/proofs/ol55/2247' and 'touch .tmrw/proofs/ol55/2243/no-capture' failed with 'Read-only file system': the sandbox mounts the whole .tmrw of the project read-only, although the policy already exempts the engine's outputs (proofs, skills-proposed) for the file tools. tmrw capture --out .tmrw/proofs/<item>/<step> cannot write its captures there.