# A pull request labelled full-ci runs the long checks

**What.** Found reviewing the working-in-parallel page for direct pushes to main. A pull request never ran the long checks (local models, ONNX Runtime, llama.cpp, PostgreSQL tables, the Windows replay guard, platform parity, the demo gates, deploy manifests, the bit-identical rebuild), even with `full-ci`: the merge queue ran them before main. Once the queue is gone, a change's first long check would be on main, after it lands, whatever its label.

**Change.** `changed-code.yml` answers `long_checks: true` for a pull request labelled `full-ci`, so the label tests a pull request in full before it lands, with or without a queue. The comments in `changed-code.yml` and above `ci.yml`'s `concurrency` now say what each does after the switch; the latter still described main keeping only the newest waiting push, which #1041 changed.

**Considered.** Running CI when the label is added (`labeled`). Left out on purpose, as `changed-code.yml` records: any label would start a run and cancel the pull request's current one. Label before the push to be checked, or push again.

**Tested.** Both files parse as YAML. The answer itself shows only on GitHub: the first pull request labelled full-ci after this runs its long-check jobs, and an unlabelled one skips them. Not tested before that.
