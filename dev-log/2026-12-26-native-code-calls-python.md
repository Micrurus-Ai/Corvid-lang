# Native code calls Python

**What.** Slice 2 of [a built program calls Python](../docs/proposals/python-in-a-built-program.md). A program, a server's route runner and a job runner built from a program that imports Python now call it in native code, through the same runtime path the interpreter takes. `corvid build` still refuses such a program until slice 3 places the plugin and the program's Python files beside the binary, so users see no change yet. The tests build the binary directly.

**How.**

- Code generation embeds `python_calls::python_calls_json`, read from the program as checked, before the rewrites, as the connector specs are. Each project file is named from the project, `ProgramSources::project`, which the driver now sets, with its checksum. The binary holds no machine's path.
- `emit_runtime_start` registers the calls once, with `corvid_register_python_calls(specs, program, check_at_start)`, for every program, route runner and job runner.
- `tokio_handle.rs` installs the calls with `RuntimeBuilder::python_calls`, each project file found beside the binary, and then runs `Runtime::check_python_at_start`. A replay skips the check, as on the interpreter. A refusal reads `error: <program> cannot start: <problem>`, `corvid run`'s words. The program is named by its project-relative root file.
- A route runner runs once per request, so it does not open Python just to check. Its server asks once at start with `CORVID_PYTHON_CHECK=1` (`ffi_bridge::PYTHON_CHECK_ENV`): the runtime checks as it is built, and the runner ends 0, or 1 naming what is missing. The server's side of that question is slice 3.
- The backstop in `corvid-codegen-cl/src/lib.rs` now refuses only a library, which has no start of its own to check Python first (filed as readiness 368).

**Decided.** The flag that says whether to check at start comes from code generation, which knows the entry kind. The runtime is built before a route runner selects its route, so the runtime could not tell by itself.

**Tested.** `crates/corvid-codegen-cl/tests/native_python_calls.rs` runs each program on the interpreter, with its calls installed as `corvid run` installs them, and as a built binary:

- a value (`math.sqrt`), with nothing on the built program's error stream at exit, which is the check that Python and its plugin are never unloaded;
- an exception held as the `Err`, with Python's own words compared between the engines, since the words differ between Python versions;
- a module this machine does not have, refused before the program runs, in the same words.

They sit outside the parity suite. A parity test builds only what `corvid build` builds (the gate added on `main` the same day), and `corvid build` still refuses the program until slice 3. They move into the suite then.

Before this change, code generation refused every program that imports Python.

Also run:

- the full parity suite after merging `main`: 489, the Python tests no longer among them;
- codegen lib: 78;
- runtime lib: 1112;
- driver lib: 334;
- the CLI's six Python test files.

**Not tested.**

- A route runner answering `CORVID_PYTHON_CHECK`. Its server's question is slice 3; the runner's side is three lines, read and not run.
- A job runner's start check.
- A project's own `.py` file in a built binary: it needs the file beside the binary, which slice 3 places.
- Windows and Linux. This ran on macOS only.

**Not done.** The runtime's library-catalog test, which the proposal's review asked to update for a new export, lists no `corvid_register_*` function, so there was nothing to add.
