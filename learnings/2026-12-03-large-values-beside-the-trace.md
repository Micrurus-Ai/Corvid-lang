# 2026-12-03: Traces stay small when a run makes images or audio

A value over 64 KiB, such as an image from `draw`, audio from `speak`, a `Bytes` result or a long document, is now kept once beside its run's trace, in `<run_id>.values/`. It is no longer written into the trace line.

- Replay and every trace tool get the exact value back, checked against its SHA-256.
- To copy a run somewhere, copy both `<run_id>.jsonl` and `<run_id>.values/`.
