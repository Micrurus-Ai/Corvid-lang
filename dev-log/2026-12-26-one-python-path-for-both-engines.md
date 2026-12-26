# One Python path for both engines

Slice 1 of [a built program calls Python](../docs/proposals/python-in-a-built-program.md) (#1412). The interpreter now reaches an imported Python function the way a built program will: by its `python:` name through `Runtime::call_tool`, from a spec the runtime holds. A built program still refuses Python; slice 2 (native code, the Mac session) and slice 3 (`corvid build`) follow. The feature stays open until slice 3's test runs one program on both engines.

## What changed

- **`corvid_runtime::python_calls`** (new): `PythonCallSpec { module, member, file: Option<ProjectFile>, effects, returns }`, `ProjectFile { path, sha256 }`, `python_calls_from_ir`, the embedded pair `python_calls_json(ir, project)` / `python_calls_from_json(text, beside)`, `is_python_call`, `sha256_hex` and `start_check`. `RuntimeBuilder::python_calls(specs)` installs them.
- **`PythonReturns::for_declared(&Type)`** replaces the `match` on the declared type in `corvid-vm/src/interp.rs`. It reads the type in its plain shape (a top-level `Grounded`, and a `Grounded` error type, are seen through), which is what the interpreter's decode type was.
- **`Runtime::call_tool`** routes a `python:` name to the installed spec (`runtime/python_dispatch.rs`). The branch's body is the old one, moved: the policy check, `PythonRuntime::call(.., typed: true)`, `PythonReturns::answer`, and the secret scrub of an exception's line. A `python:` name with no spec is a fault that says it is Corvid's, not the program's.
- **The interpreter** installs `python_calls_from_ir(ir)` in `Interpreter::new` (`Runtime::install_python_calls`, which skips specs already there) and calls `call_tool` / `call_tool_revealing_secrets` like any tool. `Runtime::call_imported_python` and `ImportedPython` are gone.
- **`is_native_runtime_tool`** returns true for `python:` names, in the runtime, so codegen-cl's `is_host_tool`, the native ability scan and the job workers (`host_tool_names`) read one rule. Nothing in `corvid-codegen-cl` was edited.
- **The plugin** answers a new request, `{"op":"check","modules","files"}`, and its version is 4. The check is in the same Python module as the project-file loader, so a file that imports a file beside it is named in the loader's own sentence.
- **`Runtime::check_python_at_start`**, the shared start check, skips a replay. `corvid serve` and `corvid run` (and `corvid act`, which builds the same runtime) call it after the runtime is built. Its steps: Python opens; the plugin loads and is of this version; each project file reads, and matches its checksum when one was recorded; each installed module, and each module a project file imports at its top level, is found (`importlib.util.find_spec`, following a dotted name through each package's folders, so no module's code runs).
- **`corvid-native-runtime`** turns on `corvid-runtime/python`. It adds only the code that opens the plugin; no Python is linked.
- The loaded plugin and Python library are never unloaded: they are in a `static`, which is never dropped, now with a comment saying why (a built program's `atexit` shutdown runs while Python's thread exists).
- **A refused start crashed on Python 3.14 (found in CI, fixed here).** CI's first run had two refusals that printed the right words but ended with a signal instead of exit 1: the plugin not found, and a plugin of another version. CI's kernel log showed a segfault on a non-main thread, at an address that was both the fault address and the instruction pointer, which is a jump into unmapped code. The cause: the start check opened Python on the calling thread (a worker of the server's async runtime) instead of the Python thread. When the plugin was then refused, Python's library was dropped and so closed. Opening Python 3.14's library runs its allocator's constructor, which registers cleanup for the thread that opened it. That thread exited as the refusing process shut down, and its cleanup jumped into the closed library. Before this slice, the first call loaded Python on the Python thread, which never exits, so it never showed. Two fixes, either of which closes it: Python and the plugin are now loaded only on the Python thread (`on_python_thread`, also used by `corvid doctor`'s status), and both libraries are leaked the moment they are open, so a refusal never closes them. Both refusal tests now also check that nothing follows the refusal on stderr. This was not reproduced locally: WSL has only Python 3.12, which does not crash, and fetching 3.14 was not permitted here. CI's Python 3.14 run is the proof.

## Decisions

- **The interpreter installs the specs itself.** About fifteen places build a runtime that the interpreter runs a program on (`corvid test`, the REPL, jobs, eval, replay, differential verify...). Requiring each to call the builder would leave a Python call broken wherever one was missed. Installing in `Interpreter::new`, as it already registers the program's local models, covers them all. `corvid serve` and `corvid run` also pass the specs to the builder, because they run the start check before any interpreter exists.
- **`is_host_tool` changes through `is_native_runtime_tool`.** The coordinator's note from the native session's review asked for the rule in the runtime. The lowering is the only place a `python:` name is made, and no name a program writes holds `:`.
- **A Python fault inside `try` is caught.** `RuntimeError::PythonFailed` (a missing function, an exception the declared type cannot hold, `SystemExit`) has been a `Tool` outage on the interpreter (`RuntimeError::outage_kind`), so `try ... else` catches it and `try ... retry` retries it. A reply of the wrong type is an unusable reply, also an outage. Native code's `corvid_runtime_call` turns a failed runtime call into a catchable outage too, so the engines agree with no change to the interpreter. `PythonUnavailable` and `PythonPolicyDenied` are not outages on either: a missing Python and a refused effect are not the outside world failing. New test: `a_python_fault_inside_try_else_is_caught_as_an_outage`.
- **Which Python.** The start check opens the Python the interpreter opens today (`CORVID_PYTHON_LIBRARY`, then the library `python3` reports, then the usual names). Declaring it (`[python] library` in `corvid.toml`) is slice 3.
- **A project file's path in the embedded form** is relative to the project, and `python_calls_from_json` makes it whole against the folder the program runs from. The interpreter keeps the absolute path the driver found and no checksum.
- **The install hint** names `python3.12 -m pip install <module>` (or `py -3.12` on Windows) for the Python that answered, not `sys.executable`, which inside an embedded Python is the host program. It says that a package's name can differ from its module's (`yaml` is `pyyaml`).

## Tests

- `crates/corvid-runtime/tests/python_plugin.rs`: `call_tool_reaches_python_through_the_shared_spec` (a value, an exception as `Err`, a fault, a call with no spec) and `the_start_check_passes_when_everything_is_present_and_names_what_is_not` (present, a missing module, a missing module a file imports, an import inside `try` skipped, a changed checksum). Neither compiled before: the specs did not exist.
- `crates/corvid-runtime/src/runtime/python_dispatch.rs`: `a_replay_skips_the_python_start_check`.
- `crates/corvid-runtime/src/python_start_check.rs`, `python_calls.rs`, `imported_python.rs`: unit tests of the refusal's words, the embedded form, and `for_declared`.
- `crates/corvid-cli/tests/a_python_program_is_checked_before_it_starts.rs`: `serve_refuses_to_start_without_the_python_plugin_and_names_it` (before: the server started and listened), `a_missing_module_refuses_the_run_before_it_starts` (before: the run failed at the call, with Python's traceback), `a_run_that_calls_python_exits_cleanly` (exit 0, nothing on stderr), `a_python_fault_inside_try_else_is_caught_as_an_outage`.

## Tested

In WSL (Ubuntu, Python 3.12.3, no NumPy), with the plugin built (`cargo build -p corvid-python`):

- `cargo test -p corvid-runtime --features python --test python_plugin`: `ok. 8 passed` (the 6 existing and the 2 new).
- `cargo test -p corvid-runtime --features python --lib -- python`: `ok. 14 passed`.
- `cargo test -p corvid-cli` for `a_program_imports_its_own_python_file` (`ok. 8 passed`), `a_python_exception_is_an_err` (`ok. 3 passed`, including `a_secret_in_an_exception_is_not_in_the_err`), `a_python_plugin_of_another_version_is_refused` (`ok. 1 passed`, the older plugin now refused at start), `a_python_program_is_checked_before_it_starts` (`ok. 4 passed`), `market_watchlist` (`ok. 3 passed`) and `python_imports` (`ok. 2 passed`).
- `cargo test -p corvid-vm --lib`: `ok. 349 passed; 1 ignored`.
- `cargo check --tests` over `corvid-runtime` (with and without `python`), `corvid-python`, `corvid-vm`, `corvid-native-runtime`, `corvid-driver` and `corvid-cli`.

## Not tested

- `every_recording_replays_without_python_or_the_price_tool` (in `market_watchlist`) returns early without NumPy, so it passed here without running its body. CI's Python decides whether it runs there.
- The new tests were not run against the code before the change. They are expected to fail there: the runtime tests do not compile (no `python_calls`), the server started and listened, and a missing module failed at the call with Python's traceback, not with "cannot start".
- macOS and Windows were not run. The Windows install hint (`py -3.12`) and the case where no library path is known (the Windows plugin links `python3.dll`) are covered only by unit tests of the words.
- No native build was run: native code still refuses Python, and turning on `python` in `corvid-native-runtime` was compiled (`cargo check`), not linked into a built program.
- The full workspace suite and clippy were left to CI (`full-ci`).

## Still open

- `corvid test` and `corvid jobs run` do not run the start check; a missing module there still fails at the call. The proposal named `corvid serve` and `corvid run`.
- Free-threaded Python (`3.13t`) is not named by the check; the plugin's stable ABI does not serve it.
- A dotted module whose parent is a plain module (`os.path`) is asked of Python itself, which imports the parent to answer.
- The check reports modules, not packages: the hint's package name is the module's top-level name.
