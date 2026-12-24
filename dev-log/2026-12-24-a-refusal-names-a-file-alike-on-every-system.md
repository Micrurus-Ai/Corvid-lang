# A refusal names a module's file alike on every system

Readiness item 504, found by pc on Windows with #1249.

## What was wrong

A native build that refuses something in an imported module names the module's file and line: "(in `sure_of`, lib/helpers.cor line 5)". The file was written with `Path::display`, which uses `\` on Windows, so a refusal read `lib\helpers.cor` there. The two `native_ability` tests that hold the place failed on Windows, and no CI job ran them there.

## What changed

- The refusal writes the file by `corvid_ir::module_key`: the module's path from the program's folder, joined with `/`. Native code already keys a module that way, so this is the same rule, not a new one. A module outside the program's folder keeps its full path, as before.
- CI's Windows job runs the two tests: `cargo test -p corvid-driver --lib in_a_program_of_several_files`.

## Tested

- The `native_ability` tests pass on macOS (65).
- The new CI filter selects exactly the two tests.

## Not tested

- Windows itself. No Windows machine was at hand. The tests could not fail on macOS before the change, because macOS already writes `/`. The new Windows step in CI is the proof.
