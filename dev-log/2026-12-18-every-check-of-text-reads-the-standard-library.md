# Every check of text reads the standard library

**What was weak.** Readiness 199. #841 made `compile` and `compile_to_ir` read a program's `std:` imports when it is given as text with no file. Three other places still checked the text alone:
- `compile_to_abi_with_config`, which writes the descriptor of a program's exported agents (used by `corvid trace-diff`), refused a program that imports `std:ui` with E0303;
- the effect diff's snapshot resolved each file without the names it imports;
- the meta-verifier resolved its programs the same way.

**What changed.**
- `compile_to_abi_with_config` now takes the path `compile` takes for a program with imports. It resolves and checks the program with its modules at the path that names no file (`modules::no_file()`), and lowers it as a build does. A program without imports takes the same path as before. Writing the descriptor is one function, `emit`, which both paths call.
- `effect_diff::snapshot_revision` resolves each file with `modules::resolve_at_path` at the file's own path, so the names it imports resolve from beside it, as they do in a build.
- `meta_verify` resolves with `resolve_at_path` at the no-file path, as `compile` does.

**Tested.**
- New `a_standard_library_import_gives_a_descriptor_with_no_file`. It fails without the change, with E0303 "`ui.View` names something in an imported module, but this file was checked alone", and passes with it.
- New `a_file_that_imports_the_standard_library_is_in_the_effect_snapshot`. It passed before the change too: plain resolution does not refuse a `std:` import. It stays, to hold that such a file is not dropped from the diff.
- The other `imports_with_no_file` tests, and the driver's library tests for the effect diff, the meta-verifier and the ABI (74).

**Not tested.** A revision whose files import names from each other with `use`, in the effect diff. That is the case `resolve_at_path` changes there, and no test drives it yet.
