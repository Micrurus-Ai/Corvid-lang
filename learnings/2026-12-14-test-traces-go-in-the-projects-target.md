# 2026-12-14: `corvid test` writes its trace in the project's `target/`

`corvid test` and `corvid eval` now write their traces to `target/trace` at the project's root, where `corvid run` writes its own. They used to write `src/target/trace`, which a new project's `.gitignore` does not cover and `corvid trace list` does not read.

If you have a `src/target` folder from an earlier version, delete it.

`traces: none` is about a served program: it records no request traces. Local runs and tests still write a trace in `target/trace`, which is what `corvid replay` reads.
