# The runtime does its work on a stack of its own

Readiness 750. Before this change, a built program did the runtime's work (a table write, a model call, a tool) on whatever stack its caller had. On macOS a built program that adds a row was stopped by the system at `ulimit -s 1024`. A host that called a built library from a thread with a small stack was ended the same way.

## What changed

- **`crates/corvid-runtime/src/ffi_bridge/work_stack.rs` (new):** `on_work_stack` runs work on the calling thread, switched to an 8 MB stack (`WORK_STACK_BYTES`) that the thread keeps after its first use.
- **`arm_scheduler::wait`:** outside an arm, it boxes the future and polls it on the work stack. Boxing comes first because the debug-build future of a table write is larger than a small stack. Without the box, carrying it by value to `on_stack` overflowed at 256 KB.
- **`ARM_STACK_BYTES`** is now `WORK_STACK_BYTES`, so there is one number for both.
- **The runtime's tokio threads** are given the same stack size.

The design and the alternatives considered are in `docs/proposals/the-runtime-works-on-a-stack-of-its-own.md`.

## Tested

- `cargo test -p corvid-runtime --lib`: 1263 passed. This includes three new `work_stack` tests: 4 MB of work on a 256 KB thread, a panic coming back out, and a wait inside work.
- New `crates/corvid-cli/tests/the_runtime_works_on_a_stack_of_its_own.rs`: 2 passed. One case is a built program at `ulimit -s 256`; the other is a built library called from a 256 KB thread. Both give the interpreter's answer, `card 1; 1 cards`. With the runtime change taken out, the test process aborted from the stack overflow.
- Also passed:
  - `a_program_the_system_stops_says_so`, `built_server_live`, `a_program_that_fans_a_stream_out_builds` and `a_streamed_action_is_recorded_when_it_ends`;
  - `corvid-driver`'s `parallel_profile` (25) and `native_prompt_streams` (5);
  - `corvid-codegen-cl`'s parity `outages` (24).

## Not tested

- Windows and Linux locally. CI runs both. The library test runs on every system; the program test runs on Unix only, because Windows sets a program's stack in its link.
- Below 256 KB. At 128 KB a table write is still stopped, because the program's own generated code and its call into the runtime use the caller's stack. The proposal says so.
