### Codegen takes grounded kind codes from the runtime; the workspace builds warning-free

Every build warned that `GROUNDED_FIELD_NUMBER` was never used. The cause was the copied-mapping pattern AGENTS.md warns about.
- Codegen passed `corvid_grounded_sources_attach` the kind codes `0`, `1` and `2` as literals, with a comment saying they were the runtime's `GROUNDED_FIELD_*`.
- The runtime's `match` treated any code it did not name as a number, so the number constant was dead.
- If the two copies ever drifted, a string or record would silently have been treated as a number.

**Now:** the runtime exports the three constants and codegen reads them. The runtime names each kind and stops loudly on any other, since only a compiler bug can send one.

The same pass removed the workspace's other build warnings:
- a test-only `corvid_release` declaration whose signature clashed with the others;
- two needless `mut`s in `cdylib_emission.rs`.

`cargo check --workspace --all-targets` is warning-free.
