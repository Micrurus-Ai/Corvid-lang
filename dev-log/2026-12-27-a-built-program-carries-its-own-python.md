# A built program carries its own Python

**What.** Slice 4 of [a built program calls Python](../docs/proposals/python-in-a-built-program.md): `[python] bundle = "3.12.8"` in `corvid.toml` makes `corvid build` fetch that exact standalone CPython, check it against a pinned SHA-256 and unpack it beside the binary, so the built folder runs on a machine with no Python. The design is in the proposal's "Slice 4 design" section, written before the code.

**How.**

- `corvid-types/src/config.rs`: `[python] bundle`, `PythonLibrary::Bundled(version)`. `declared_python_library(library, bundle)` refuses both lines together ("declare one") and a version that is not three numbers starting with 3. The "Python library required" message now names `bundle` too.
- `corvid-runtime/src/python_bundle.rs` (new): the one rule for where a bundle goes and where its library is inside it (`python-<version>/` at the binary's `../`; `lib/libpython3.N.so.1.0`, `.dylib` on macOS). The build places by it and the runtime opens by it.
- `corvid-runtime/src/python_library.rs`: `declared_in(config, built_program)` returns a `DeclaredPython { library, home }`. A bundle is resolved only for a built program (the runtime builder passes the folder of the `corvid.toml` beside the binary); on the interpreter it is `None`, so `corvid run` looks its Python up as before.
- `corvid-runtime/src/python_plugin.rs`: after opening the bundled library, and only when it is the bundled one and `CORVID_PYTHON_LIBRARY` did not name another, the runtime calls `Py_SetPythonHome(bundle)` and sets `Py_NoUserSiteDirectory = 1`, both stable-ABI names, before the plugin starts Python. A bundle that does not open is refused in its own words ("the Python bundled with it … Build it again … copy the whole build folder").
- `corvid-runtime/src/python_start_check.rs`: a module missing from a bundled Python is not told to `pip install`; it is told the bundle has only the standard library for now, and to use `library`.
- `corvid-driver/src/build/python_bundle.rs` (new): the pinned table (3.12.8, `install_only_stripped`, release `20241219`, Linux x86-64 and ARM64, macOS x86-64 and ARM64), `platform_of_build`, `pinned_for` (unknown version, unknown platform and Windows refused by name), `obtain` (`--python-from`, then the cache, then HTTPS; 256 MiB cap; a wrong hash deletes the partial file; `CORVID_OFFLINE=1` fetches nothing and says what to do), and `unpack` (into `python-<version>/`, with a marker of the archive's hash so the next build skips it).
- `corvid-driver/src/build/python_beside.rs`: `PythonBuild` carries the pin and the `--python-from` file; `place` unpacks the bundle; `check_bundle` runs the built binary with `CORVID_PYTHON_CHECK=1` and nothing naming another Python, so the program's own start check judges the bundle at build time; `python_from_without_bundle` refuses the flag when no bundle is declared; `unused_bundle` warns; `bundled_for_the_built_program` keeps `corvid run` (choosing its tier) on the interpreter.
- `corvid-driver/src/build/mod.rs`: `NativeBuildOptions { python_from }` and `build_native_to_disk_with`, `build_job_runner_to_disk_with`, `build_server_to_disk_with`; the old functions pass the default, so no caller changed.
- `corvid-cli`: `corvid build --python-from <FILE>`, refused for a target that places no Python.
- **Mac's area, one change:** `corvid-runtime/src/ffi_bridge/tokio_handle.rs::check_python`. When `CORVID_PYTHON_CHECK=1` is set and the program checks at start (a built program or a job runner), a passing check now ends the process with status 0, through `not_a_run` and `end_process`, as a route runner already did. Before, a plain built program ran its program after the check.
- CI: a `python-bundle` job downloads the pinned Linux file once, cached by its hash, checks it with `sha256sum -c`, and runs the end-to-end test with `CORVID_REQUIRE_PYTHON_BUNDLE=1`.

**Decided.**

- **The pin is a table in Corvid, not a hash in `corvid.toml`.** A hash fetched beside the file is not a pin. A hash in the source would be, but it asks every author for five hashes of a version Corvid never ran, and could not say which versions the runtime has been proven with. The table's hashes were copied from the release's `SHA256SUMS`, and the Linux x86-64 file was downloaded and its hash checked against the row (`sha256sum`, 2026-12-27).
- **Stripped builds**, as `uv` installs them: 21 MB to fetch and 78 MB unpacked on Linux x86-64, against 67 MB and 249 MB for the unstripped build.
- **The home must be set.** Found while probing: a standalone libpython embedded in another program, with no home, read `/usr/lib/python3.12` on this Ubuntu machine (`sys.prefix` was `/usr`), the system Python's standard library under the bundle's interpreter. On a machine without that folder it would have stopped Python at start. Setting the home from the runtime, by name, needs no new plugin version and no environment variable a child process would inherit.
- **Windows is refused by name**, because `python3.dll` forwards to `python3NN.dll`, which Windows finds through the program's folder and `PATH`, not beside `python3.dll`. Filed as a widening.
- **The bundle serves the standard library and the program's own files.** `[python] packages` and `wheels` are not parsed yet. The build checks the bundle with the program's own start check, so a program that needs an installed package is refused at build time, in the start check's words, with no second list of standard-library modules to keep in step with Python. Filed as a widening at the front of the Python section of the backend and AI roadmap.
- **`corvid run` keeps the developer's own Python** (owner decision 1): with a bundle declared, `corvid run` choosing its tier runs on the interpreter and says why; `--target native` runs the built form with the bundle, placed by the build's own function.
- **A bundle with no Python import is a warning**, because one `corvid.toml` serves every entry file of a project.
- **The proof is opt-in**, because it needs the 21 MB file and ordinary CI must not touch the network; a named CI job runs it and cannot skip it.

**Tested.** On Linux x86-64 (WSL2, Ubuntu, which has a system Python 3.12), 2026-12-27:

- `crates/corvid-cli/tests/a_built_program_carries_its_own_python.rs`, with `CORVID_TEST_PYTHON_BUNDLE` naming the pinned file and `CORVID_REQUIRE_PYTHON_BUNDLE=1`: `test result: ok. 2 passed; 0 failed` (19 s). It builds with `--python-from` and `CORVID_OFFLINE=1`, copies `target/` to a new folder, runs `bin/main` with an empty environment (no `PATH`, no `PYTHON*`, no `CORVID_PYTHON_*`, no `HOME`), and holds that `sys.prefix`, `statistics.__file__` and every `libpython` in `/proc/self/maps` are inside the copied bundle; then that the copy without its bundle refuses to start in the bundle's words; and that a program importing a package the bundle lacks is refused at build time, naming it and the narrowing.
- By hand, the same kind of program built and run in a mount namespace (`unshare -m`) with a tmpfs over `/usr/lib/python3.12`, so the system's standard library was gone: it answered with `sys.prefix` and `statistics.py` from the bundle. Hiding the system `libpython3.12.so.1.0` the same way did not work on this WSL (a bind mount over a file failed), so the library half of that proof rests on the `/proc/self/maps` check above. `corvid run` of the same program said "running via interpreter: this program bundles Python 3.12.8 for its built form …" and answered from `/usr`, the developer's Python.
- Library suites: `corvid-types --lib` 799 passed; `corvid-driver --lib` 356 passed; `corvid-runtime --lib --features python` 1136 passed, 2 ignored; `corvid-cli --bin corvid` 459 passed.
- The Python tests that were there before, unchanged and passing: `a_python_call_runs_alike_on_both_engines` 4, `a_program_imports_its_own_python_file` 8, `a_python_exception_is_an_err` 3, `a_python_plugin_of_another_version_is_refused` 1, `a_python_program_is_checked_before_it_starts` 4, `python_imports` 2; codegen's `parity python_calls` 3 and `native_python_calls` 3.
- `cargo check --workspace --tests`: finished; its one warning is an unused import in `a_web_build_error_points_at_the_authors_file.rs`, which was there before.
- `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes, including "every line of what works today has evidence".

**Not tested.**

- macOS and Linux ARM64: their rows are pinned and use the same code, but no machine here runs them. Filed for the Mac session.
- Windows: refused by name; the refusal is unit-tested.
- A real download through `fetch_over_https`: the end-to-end test uses `--python-from` with `CORVID_OFFLINE=1`, and the unit tests fetch through a stand-in. The file used was downloaded by hand from the same URL the table builds.
- A built server and a job runner with a bundle: the same placement and the same start check, but the end-to-end test builds a plain program only.

**Found.** Listed in the report: the start check's `pip install` hint was wrong for a bundle (fixed here); a plain built program ran its program after `CORVID_PYTHON_CHECK=1` (changed here, Mac's area, one function).
