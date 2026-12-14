---
id: mh2w
title: "Garde · clippy rouge sur step_outputs.rs:1020 (unnecessary_lazy_evaluations)"
status: proposed
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzn
---
cargo clippy -p tmrw --all-targets -- -D warnings échoue sur main : crates/tmrw/src/daemon/step_outputs.rs:1020, (!lines.is_empty()).then(|| ...) doit devenir then_some. La garde complète (nightly) sera rouge.