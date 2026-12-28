# A built program honours a test switch only when built for tests

2026-12-28. Readiness 633, slice 3 of `docs/proposals/test-switches-work-only-in-a-test-build.md`: the build's mark, native code's call sites, the built server, the job runner, and the tests and tools that start built code. Slice 2 (#1519) made the decision and the interpreter's commands; with this slice the same rule holds in native code.

## What was wrong

What `corvid build` made read all four test switches from its environment and said nothing, whatever it was built for. `corvid build --for-tests` was accepted and changed nothing. A built program or server deployed with `CORVID_TEST_MOCK_LLM=1` or `CORVID_APPROVE_AUTO=1` in its environment answered every model call from a stand-in or approved every approval.

## What changed

- **The mark is in the code.** A build for tests emits one call, `corvid_built_for_tests(quiet)`, where what it makes starts: in every compiled `main` and in a library's `corvid_library_declare`, before the runtime is built. A plain build emits nothing. `ffi_bridge::build_mark` keeps the mark and decides through `test_switches::decide(&MadeFor::built_program(mark))`. Neither the environment nor a file beside the binary can give a plain build the mark.
- **Both runtime starts decide.** A program's start and a library's start call `build_mark::honoured()` first. A plain program refuses to start with a switch set and names it; a plain library returns the refusal from each call, and answers again once the host removes the switch. The approver reads `approves_all()`, the model wiring takes the decision, and the two copies of the fixed-number tool list in `ffi_bridge` became one call, `tool_stand_ins(&switches)`.
- **A runner keeps the line to itself.** `corvid run --target native` and a worker say the line before they start a binary, so what they start is built quiet (`BuiltFor::started_by_one_that_says_the_line`). A route runner and a job runner are quiet for the same reason.
- **The built server decides in its parent.** The parent carries `test_switches.rs` word for word (`TEST_SWITCHES_SOURCE`) and a constant `BUILT_FOR_TESTS`, and decides with `MadeFor::built_server` at the top of `main`: it says the line once, or refuses and exits 1.
- **The caches keep the two apart.** `corvid run`'s native cache adds `-for-tests` to the key of a test build, so a plain run never starts a test build from the cache, nor the reverse. `build_or_get_cached_native_for_tests` is the same cache for tools and tests that start the binary with a switch set.
- **The job runner.** A worker started with `--for-tests` builds its runner for tests; any other builds it plain.
- **Tools.** `corvid verify`'s native run, the shadow daemon's native replays (which approve themselves) and the benchmark runner ask for a test build.
- **Tests.** The tests that start built code with a switch set ask for a test build: the codegen parity, replay and record tests through a local wrapper; the driver tests through `NativeBuildOptions::for_tests()` and `build_or_get_cached_native_for_tests`; the library tests through `BuiltFor::for_tests()`; the CLI's host bindings, native routes and bundle fixtures through `--for-tests`. The hand-written C program in `ffi_bridge_smoke` calls the mark itself.
- **`a_test_switch_is_honoured_only_in_a_run_made_for_tests`** is no longer ignored. It runs a plain build and a plain built server beside a plain `corvid serve`, and a test build beside `corvid serve --for-tests`, and compares the refusals, the answers and the line.

## Decisions

- **A call, not a data symbol.** The mark could have been an exported constant the runtime looks up. A call needs no symbol lookup, works the same in a program and a library, and a plain build simply has no call to make.
- **The bundle keeps its plain library.** The bundle fixtures record their traces with the model stand-in. Building the bundled library for tests would have made `corvid bundle verify`, which rebuilds it plain, fail its byte comparison, and would have shipped a test build inside a bundle. The fixtures record from a separate test build of the same source, and the trace replays against the plain library.
- **A test build links its tools as a plain build does.** A first version had a test build with no tools library look every tool up by name at run time, so a stand-in could answer for a tool nobody linked. It also dropped the tools the runtime's own library carries, and a driver test caught it. A test build now differs from a plain one by its mark only; a program whose tools are not linked is refused by name, as before.
- **The library example is built for tests.** Its hosts set the model stand-in, so its README's build line gains `--for-tests`, with a sentence saying to ship a library built without it.

## Found

- `cargo test -p <crate> --tests` stops at the first test binary that fails. The first run of this slice hid every test after `ffi_bridge_smoke`. Run with `--no-fail-fast` when one change touches many test files.

## Tested

- `cargo check --workspace --all-targets`: clean.
- `cargo test --no-fail-fast --tests` for `corvid-codegen-cl`, `corvid-driver`, `corvid-runtime` and `corvid-cli`: all pass, after three fixes found by the run itself (the hand-written C program's mark, the tool rule above, and the test-build server and the library example's hosts in the two CLI files that start them with a switch). `corvid-shadow-daemon` and `corvid-differential-verify` passed on the run before the tool rule changed; neither reads it.
- `a_test_switch_is_honoured_only_in_a_run_made_for_tests`: all eleven tests pass, the one that ran ignored among them.
- `a_plain_library_refuses_each_call_while_a_test_switch_is_set`: new, passes.

## Not tested

- The benchmark runner (`benches/corvid/runner`) is a workspace of its own and was not compiled; its change is the one call renamed to `build_or_get_cached_native_for_tests`.
- Windows and Linux: run on macOS only. CI runs both.
- The library example's C, Python and Rust hosts were run only through `shared_library_catalog`'s C hosts and `host_bindings_integration`'s Python host, not by hand from the README.
