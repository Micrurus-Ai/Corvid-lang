# A built program joins and splits paths

Readiness 599.

**What changed.** `corvid build` used to refuse every call to `std:path` (`path_join`, `path_parent`, `path_filename`, `path_extension`, `path_is_absolute`), saying it runs on the interpreter only. A built program now runs them, with the same answers.

**How.** Native code already sends a call to a tool the runtime implements through `call_tool`, the dispatch the interpreter uses, and that dispatch already answered the five path tools (`runtime/path.rs`). Only the gate that decides which runtime tools a built program may call (`is_native_runtime_tool`) left them out. `path::is_path_tool` names them, next to the `dispatch` that answers them, and the gate asks it, as it asks `uuid::is_uuid_tool`. There is no second copy of the path rules.

**Tests changed.** Two driver tests used `path_join` as their example of a standard tool a build refuses. They now use `cache_get`. The list of modules a build refuses no longer has `std:path`.

**Tested (macOS).**
- New: `std_path_answers_alike_on_both_engines`. Six paths (a join, a nested join with non-ASCII text, a bare name, an absolute path, two extensions, the empty path), each with all five tools, compared on both engines.
- Also passed: the driver's standard-tool tests (5).

**Not tested.** A built server calling `std:path` (it uses the same runtime call). Windows, whose separator differs: both engines use the same Rust `Path` code there too. CI runs Windows and Linux.

**Checked, not fixed: 811.** With `cargo` off `PATH`, a native run from a source tree built and ran. The error text the item quotes is no longer in the code. Left open with that note.
