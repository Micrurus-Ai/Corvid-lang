### Propose: a built program calls Python

**Why.** `import python` runs only on the interpreter, and `corvid build` refuses any program that uses it. So a program that imports Python cannot be built or served as a built server. Interop on both engines is the launch's first priority, and a feature counts as done only when it runs on both.

**What the proposal says** ([python-in-a-built-program.md](../docs/proposals/python-in-a-built-program.md)).

- **How a built program reaches Python.** It loads the `corvid_python` plugin the interpreter already uses, at run time, through the runtime call every native tool call makes. Linking libpython and running a Python subprocess were weighed and rejected.
- **One path for both engines.** The interpreter moves onto that same path, so there is one marshalling path and one checking path.
- **Which Python is declared.** A built program uses the Python that `[python] library` in `corvid.toml` names, or `found` to look it up as `corvid run` does. Without that line, the build is refused.
- **It refuses to start, by name,** when Python, a module or a project file is missing or changed. It never fails at the first call.
- **Python files travel with the binary.** The project's own Python files are copied beside the binary, with checksums.
- **Replay and the job journal need nothing new,** because both already answer before the plugin is reached.
- **Five slices,** each with its owner. The native session (Mac) builds the `ffi_bridge` and `codegen-cl` half; I build the shared runtime code, the driver, packaging and docs. One test runs the same program on both engines and on both servers.

**Found on the way.**

- The approval of a `human_required` Python import is kept only in the interpreter's environment, so native code has no way to honour it. The proposal schedules moving it into the runtime as slice 4, and refuses the case by name until then.
- A built server runs each request in its own process, so each request would pay for starting Python. Slice 3 measures this, and slice 5 keeps Python warm if the cost matters.

**Tested.** Nothing runs yet; this is the design. I read the code paths it names on `origin/main` at 6b71f69eb:

- `python_plugin.rs`, `python_ffi.rs`, `imported_python.rs`;
- `dispatch_tool` in `llm_dispatch.rs`;
- `corvid_runtime_call` in `typed_json.rs`;
- `lower_runtime_call` and the tool lowering in `codegen-cl`;
- `host_tools.rs`, `native_ability.rs`, `models_beside.rs`, `tokio_handle.rs`'s connector install;
- the interpreter's Python call in `interp.rs`.

**Not tested.**

- How each engine words a Python fault today was not compared. Slice 2 compares them first.
- How a built program refuses a `tool` implemented only in `tools.py` was not checked.
- The example program and its output in the proposal are the design, not a run.
