---
id: hrcr
title: "Tests : pool::tests::a_claimed_place_stays_taken_until_given_back échoue par intermittence"
status: proposed
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz
---
crates/tmrw-worktree/src/pool.rs:213 (assert !taken après release) a échoué une fois sur deux lancements de cargo test -p tmrw-worktree sur le VPS le 2026-12-13, vert seul et au lancement suivant. HELD est global au processus : à vérifier si un autre test tient le même verrou ou si taken() teste le flock par un second descripteur du même processus.