# A built program runs its Python

**What.** Slice 3 of [a built program calls Python](../docs/proposals/python-in-a-built-program.md), finished. With slice 2 (#1437, which this branch is stacked on) a program that imports Python runs on the interpreter and as native code with the same answers, refusals and trace, so the feature is done under "Done means the interpreter and native code".

**How.**

- `native_ability.rs`: `NotNativeReason::PythonImport` is gone. A Python call is a runtime call, as slice 1 made it. A call whose effects need approval (`IrTool::python_approval_required`) is refused by name, `PythonApprovalNotNative`, because which call was approved lives in the interpreter's environment until slice 5 moves it into the runtime. Without this refusal a built program would have made the call with no approval check at all. A library build stays refused by codegen (readiness 368), `--target=wasm` by codegen-wasm.
- The driver's held `PYTHON_CHECK_ENV` is removed; `server_render.rs` and its test read `corvid_runtime::ffi_bridge::PYTHON_CHECK_ENV`.
- A declared `[python] library = "<path>"` is the Python both engines open. New `corvid_runtime::python_library` reads the line from the `corvid.toml` the runtime already reads its model catalog from (`CORVID_CONFIG`, a built program's own file beside it, or the nearest above the program), so the interpreter and a built program read one file by one rule. `RuntimeBuilder::build` stores the result; `Runtime::check_python_at_start` and every Python call hand the path to the plugin loader (`python_plugin::declare_library`) before Python opens. A built server's route runner makes its first call with no start check, which is why the call hands it over too. A path that does not open refuses, naming it and who named it. `CORVID_PYTHON_LIBRARY` still overrides. A relative path is read from the folder of that `corvid.toml`. On Windows a named library is opened by its whole path before the plugin. The value is checked by `corvid_types::declared_python_library`, which `python_library` now calls, so build and run use one rule.
- `corvid run --target native` places the files and the plugin. `prepare_built_program`, which `corvid run` and the shadow daemon call before each start, calls `build::place_python_beside`, which is `PythonBuild::of` and `PythonBuild::place`, the build's own functions. The native cache key gains a digest of the embedded Python calls, which hold each file's checksum, so an edited `.py` file builds a new binary and never hits a cached one that would refuse to start. A program with no `[python] library` is refused natively in the build's words; `corvid run` without `--target` then runs it on the interpreter and says why.
- `crates/corvid-codegen-cl/tests/native_python_calls.rs` moved to `tests/parity/python_calls.rs`, building through `super::build_native_to_disk`, the gate that refuses what `corvid build` refuses.

**Decided.**

- `corvid run` (no `--target`) on a program with the line now goes native, as every program native code can build does. Without the line it stays on the interpreter, so every existing Python test and project, none of which declares one, runs as before. Requiring the line for `--target native` matches `corvid build`; reading it at run time, not baking it in, keeps a built program's Python the deployment's.
- The declaration is read in the runtime, not passed from the driver, because the native side builds its runtime in `ffi_bridge`, which this slice does not touch, and the builder already resolves the config file for both engines.

**Tested.** `crates/corvid-cli/tests/a_python_call_runs_alike_on_both_engines.rs`, one program with a project `.py` file (which imports `statistics`) and `statistics.median`, a typed record return and an exception held as `Err`. `CORVID_PYTHON_PLUGIN` is removed, so the built ones find the plugin and file only where the build placed them, and the binary runs from a folder outside the project:

- `corvid run --target interp` and the built binary print the same line, `plan 81 (73 to 89); no plan: ValueError: need at least 7 days of sales, got 3; median 12.0`, and record the same `python:` `tool_call`/`tool_result` events; each recording replays with the `.py` files and placed plugin deleted and `CORVID_PYTHON_LIBRARY`/`CORVID_PYTHON_PLUGIN` pointing nowhere.
- `corvid serve` and the built server answer `/plan` (200 with the plan; 422 with the `Err`) and `/typical` (12.0) alike, with the same Python events per request.
- A missing module stops all four before work, the servers before they listen, with the same sentence after "cannot start:".
- A declared library path that is not there stops `corvid run` and the built binary with the same sentence, naming the path.

Result: `test result: ok. 4 passed; 0 failed` (154 s). Also: driver lib `341 passed`; runtime lib filtered to `python`, `18 passed` (includes the new `python_library` tests); parity `python_calls` `3 passed`.

**Measured: the first-call cost in a built server.** Each request runs in its own route runner process, so each request that calls Python starts Python and imports. The bakery program built with `corvid build --target=server`, three POSTs to each route with `curl`, 2026-12-26, on an Intel Xeon Silver 4208 (4 cores visible) under WSL2 (Linux 6.18), Python 3.12.3, the corvid CLI and native runtime from a debug build (the generated server itself is a release build):

| Route | Run 1 | Run 2 | Run 3 |
| --- | --- | --- | --- |
| `/counted`, no Python | 0.035 s | 0.031 s | 0.030 s |
| `/typical`, calls a project file that calls `statistics.median` | 0.193 s | 0.216 s | 0.206 s |

So Python costs about 0.17 s per request here, roughly six times a request without it, with a module as light as `statistics`; NumPy would add its own import. The runtime was a debug build, so a release build may be faster; not measured. This is enough to matter for a busy server, so slice 6 (a warm runner) is worth doing; the decision is left to that slice.

**Found.** The parity gate made the move straightforward. The `corvid run` native cache would have served a stale binary that refuses to start after any edit to a `.py` file; fixed here by the cache key.

**Not tested.**

- Windows and macOS. Everything ran on Linux (WSL2). The Windows path that opens a named `python3.dll` by full path is written and not run. The CLI build-through tests need a C toolchain and the native runtime; whether CI runs them on Windows was not checked here, and none of the Python build tests ran there before this change.
- `corvid run --target native` and Auto `corvid run` on a Python program were not run end to end; the placement function is the one `corvid build` uses, which the four-way test runs.
- A job runner calling Python.
- The full CLI and parity suites, and the release build.
- A built program on a machine with no Python at all: covered for replay only.
