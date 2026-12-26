# `corvid build` places a program's Python beside it

The parts of slice 3 of [a built program calls Python](../docs/proposals/python-in-a-built-program.md) that do not need slice 2 (native code calling Python, being built by the native session). The driver's refusal of `import python` (`NotNativeReason::PythonImport`) stays, so no user sees a change yet. Slice 3's last step lifts it once slice 2 merges.

## What changed

- **`[python] library` in `corvid.toml`** (`crates/corvid-types/src/config.rs`): `PythonConfig`, `PythonLibrary { Found, Path }`, and `python_library(config)`, which refuses a missing line with "Python library required" and names `"found"` and `"<path>"`. Unknown keys under `[python]` are refused (`deny_unknown_fields`), as under `[models]` and `[jobs]`.
- **`crates/corvid-driver/src/build/python_beside.rs`**, new:
  - `PythonBuild::of` derives the Python part of a build from the IR through slice 1's `python_calls_json`, written from `python_project_root` (the folder `corvid check` holds every Python import inside, now `pub`). It refuses without `[python] library`, then without a plugin, before anything is compiled.
  - `PythonBuild::place` copies each project file to its path from the project, beside the binary, and the plugin to the build's `lib/`, the binary's `../lib/`. The copies are checked with the start check's own rule for files.
  - `PythonNeeds` is the needs list: the declared Python, the plugin, the installed modules, the files with their SHA-256. `corvid build` prints it with `PythonNeeds::lines`.
- **Wired into `build_native_entry`** after the native refusal, for programs, built servers' route runners and job runners. The call is unreachable until the refusal is lifted.
- **A built server asks its route runner for the Python start check once, before it listens** (`server_render.rs`, `check_python`, after the table check). It starts the runner with `CORVID_PYTHON_CHECK=1`; exit 1 prints the runner's refusal and the server does not start. `NativeBuildOutput::checks_python` is set for a server build that serves routes and imports Python. The runner's side of this check is in the native session's branch; until it merges, the name is held once in the driver (`python_beside::PYTHON_CHECK_ENV`) and is replaced by the runtime's constant then.
- **`corvid_runtime::python_plugin::plugin_path`** (and `plugin_candidates`, now `pub`): the plugin a Python call would load. The build copies that one, so the plugin a build places is the one `corvid run` uses. `python_status` reads it too.
- **`corvid_runtime::python_calls::check_project_files`**: the start check's step for project files, moved out of `python_start_check.rs` unchanged and called from the same place. It needs no Python, so a build and a test can apply the rule the program applies at start.
- Docs: `docs/guides/ffi-python.md` ("Which Python a built program uses", marked as not built yet), the `corvid.toml` list in `docs/book/14-project-layout.md`, the layout written into the proposal, and the slice 3 line of `docs/backend-ai-roadmap.md`.

## Decisions

- **The layout: `target/bin/<program>`, `target/lib/<plugin>`.** The runtime already looks at the binary's `../lib/` second, and a built server's route runner is the program in `bin/`, so the program, the route runner and the job runner find one plugin. The server wrapper in `target/server/` runs no Python. This answers the native review's point 6. The other choice, the plugin beside the binary in `bin/`, also works for the runtime, but `lib/` is what an installed `corvid` uses and keeps `bin/` to programs.
- **One projection for the files and what the binary embeds.** The placed paths and checksums are read back from `python_calls_json`, not worked out a second time. `PythonBuild::embedded` is that JSON. Slice 2's code generator should embed this string from the driver, not call `python_calls_json` with another folder, or the binary and the placed files could disagree.
- **Copies, not hard links, for the Python files.** Model weights are hard-linked because they are large. A hard-linked `.py` would change when the project's file is edited, and the built program would then refuse to start for an edit made after the build.
- **No warning on `corvid serve` or `corvid run` when `[python] library` is missing.** The proposal lists requiring it on `corvid serve`, after a release of warnings, as an alternative "if adopted"; it is not adopted, so this slice prints nothing new on either.
- **The needs list names the modules a project file imports only as "the modules it imports".** Reading them needs Python's own `ast` module; doing it in Rust would be a second parser. The start check reads them on the machine that runs the program.
- **An unknown key under `[python]` is refused.** The keys the owner has decided on (`packages`, `wheels`, `bundle`) are refused by name until they are built, never accepted and ignored. A project whose `corvid.toml` already had a `[python]` table with other keys would now be unreadable. No Corvid release gave `[python]` a meaning, and nothing in the repository writes one, so no release note is added; `corvid build`'s output and refusals do not change in this pull request.
- **Refusals are plain errors, not new diagnostic codes.** They are about the project's `corvid.toml` and the `corvid` installation, not a place in the source.

## Found and fixed

- **A Python function the program never calls crashed the compiler.** Lowering turns every declared Python function into a tool and reads its signature's types, but the checker recorded those types only where a call was checked. A program that declared `fn median(values: List<Float>) -> Float` and never called it stopped with "internal compiler error: the type checker did not record the type reference". Found when this slice's test program declared a function it did not call. `record_signature_types` now records each Python function's signature, as it does a tool's. Held by `corvid-types`'s `an_uncalled_python_functions_signature_is_recorded`, seen failing before the fix (`List<Float>` at 74..85 is not recorded) and passing after. In its own commit.

## Found, not fixed here

- `corvid run --target native` (`prepare_built_program`) places models beside its cached binary, but nothing places Python there. Whether a native run asks for `[python] library` is open (the proposal keeps `corvid run` on today's lookup). Recorded on the slice 3 line.
- The runtime opens Python's library only from `CORVID_PYTHON_LIBRARY` or its own search. A declared `library` path is not read by the runtime yet; that is part of slice 3's remaining work with slice 2's start-up.
- The roadmap's slice 1 line is still unticked although #1413 merged. Left for the slice's own bookkeeping.

## Tested

All on Linux (WSL), 2026-12-26.

- `cargo test -p corvid-types --lib`: 796 passed, among them `python_library_tests` (the refusal and its words, a declared value read as written, a misspelt key refused) and `an_uncalled_python_functions_signature_is_recorded`.
- `cargo test -p corvid-runtime --features python --lib python`: 14 passed, before and after `cargo build -p corvid-python`, so slice 1's start check tests still pass after the move.
- `cargo test -p corvid-driver --features python --lib python`: 10 passed. Among them, the rendered built server asks its runner for the Python check before it binds, and `build::python_beside::tests` holds the refusal without `[python] library`, no declaration needed without Python, the plugin placed in `target/lib/` and the file in `target/bin/python/` with the checksum the binary embeds, a changed file refused by `check_project_files`, and the printed list line for line. The new tests did not compile before this change (the functions are new); the three that compile the program first failed on the compiler crash above until it was fixed.
- `cargo check -p corvid-driver --tests` (without the `python` feature) and `cargo check -p corvid-cli`, before the server check was added; the driver tests above ran after it.
- Not run here: the corvid-cli Python tests (`python_imports.rs`, `a_program_imports_its_own_python_file.rs` and the rest) and the full workspace suite. The pull request carries `full-ci`.

## Not tested

- A built server refusing to start on a machine without what its Python needs: the rendered server is tested to ask before it binds, but no runner answers `CORVID_PYTHON_CHECK` until native Python calls merge, so the two have not run together.
- A full `corvid build` of a program that imports Python: the driver still refuses it, so the wiring in `build_native_entry` has not run. It runs when the refusal is lifted.
- The plugin lookup in a real installation (`installed_plugin`): the tests hand the plugin in, since which plugin a test binary finds depends on the build directory.
- Windows and macOS: run on Linux (WSL) only. The layout code uses no platform paths; CI runs the rest.
