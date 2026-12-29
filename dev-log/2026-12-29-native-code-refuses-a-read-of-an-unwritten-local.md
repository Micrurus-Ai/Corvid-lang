# Native code refuses a read of a local nothing wrote

Readiness 565. Cranelift reads a variable that no path wrote as zero, without a word. So if a gap in the checker ever let through a read of a name that some path leaves without a value (`E0275`), a built program would answer `0`, an empty text or the empty list where the interpreter stops. That is what happened before `E0275` existed (#1404).

## What changed

- **`crates/corvid-codegen-cl/src/dataflow/unwritten_reads.rs` (new):** `unwritten_read(agent)` runs liveness over every local and returns the first one that is live where the agent begins, other than a parameter. It also leaves out names an expression binds for itself: a replay arm's capture and a retry's caught failure.
- **`dataflow/cfg.rs`:** the CFG builder takes a `ReadScope`.
  - `Refcounted` is what ownership has always used, and nothing in it changed.
  - `Every` records reads of every local. It leaves out two things that are ownership's own, not reads the program makes. One is the read a rebinding makes of the old value in order to release it. The other is the exit edge from the head of `while true`, which a run leaves only by `break`.
- **`lowering.rs`:** before the ownership pass, each agent is checked. If the check finds a read, the agent is refused as an internal compiler error that names the local and the agent, in every build.
- **`errors.rs`:** a new `CodegenErrorKind::Internal`. The driver's `late_refusal` counts it as code generation's own refusal, as it already counts `Cranelift`, so `corvid run` says it is a bug in Corvid.

The design is in `docs/proposals/native-code-refuses-a-read-of-an-unwritten-local.md`. The two scope rules were found by the parity suite: my first version refused six programs the checker accepts. Those were a name first bound in both arms of an `if`, and a name first bound in a `while true` loop and read after it.

## Tested

- `cargo test -p corvid-codegen-cl`: every suite passed. Parity passed 499, including `loop_ownership` and `rebinding`, which held the six programs above. The library passed 88, with three new tests in `dataflow.rs`:
  - a read that one branch leaves unwritten is found, and named;
  - a read that both branches write first is not found;
  - a parameter read is not found.
- `cargo test -p corvid-driver`: every suite passed (223 result lines).
- `corvid verify --corpus tests/corpus`: it exits `1` only on `should_fail/tier_disagree.cor`, the deliberate fixture.
- `cargo check --workspace`.

## Not tested

- No source program reaches the refusal, because the checker refuses each one first. That is the point, so the refusal is held by unit tests that hand the check IR directly.
- `corvid-cli`'s native tests did not run locally. CI runs them.
