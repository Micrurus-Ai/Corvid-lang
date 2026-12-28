# 2026-12-28: a built program shows where a run-time error happened

Readiness 724, found by Desktop with 623 (#1498): an arithmetic error in an imported module's agent named no file and no line in a built program. Looking closer, a built program never showed a place the way the interpreter does: in the root file it said `corvid: runtime error: modulo by zero, at line 3`, and a list read past its end said no line at all. The proposal is `docs/proposals/a-native-run-time-error-shows-its-place.md`.

## What changed

- `ffi_bridge/stop_place.rs` (new): the record code generation writes for each operation that can stop (the root file's line, then the interpreter's place lines), and `StopPlace`, which reads it and stops the program as the interpreter does: `error:`, the interpreter's words, then the place. Without a record it says what a built program said before.
- Every export that took a line now takes a record's address: `corvid_runtime_fail`, `corvid_library_arithmetic_failed`, `corvid_float_arith_failed`, `corvid_float_to_int_failed`, `corvid_float_tree_failed` (one place for each operation in the tree), `corvid_range_length`, `corvid_range_out_of_memory`, `corvid_int_abs`, `corvid_int_pow`, `corvid_float_pow` and `corvid_float_sqrt`. `corvid_list_bounds_error` took none and now takes one.
- `lowering/runtime_call.rs`: `emit_stop_place` writes the record from `place_text`, the same text `emit_call_place` writes for a failed call, so a call and an operation are placed by one rule. That rule knows each agent's own file since 623.
- A failure held inside a library's call or a row keeps the words its reader has always had, with the root file's line, read from the record.

## Decisions

- The interpreter's whole form, not `at src/counting.cor:2:12` on the old one line. A failed call already printed the interpreter's form, so a second form for an operation would have been a second copy of how an error is shown.
- The interpreter's words come from where it gets them: `arithmetic_error::reason` for an arithmetic error, and the sentence alone for a list read and for memory a range could not get. These are the interpreter's `Arithmetic`, `IndexOutOfBounds` and `Other` kinds.
- The record carries the root file's line as well as the place, so a library host reads exactly what it read before.

## Found and fixed on the way

- A list read or written past its end named no line in a built program. It now shows its place, in this change.

## Tested

- New: `a_run_time_error_shows_its_place_alike_on_both_engines` stops twelve kinds in a root agent and in an imported one, and compares both engines' exit status and whole standard error. Without the change it failed on the first case.
- Changed to compare both engines' lines as a whole: Desktop's `a_root_agent_keeps_its_own_file_on_both_engines` and `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines` (agreed with Desktop), and `native_run_time_errors` and `float_arithmetic_always_stops` in the driver (4 and 4 passed).
- The wide run, on macOS: the 75 test files that run a built server, the command-line files that read a stop's words, the library tests, the parity suite, the runtime's and code generation's own tests and nine driver files. 96 test binaries, 2128 tests passed. One failed, `a_library_and_the_interpreter_answer_from_the_same_recordings`, because the runtime was rebuilt while the run was going, so the compiler and the runtime it linked did not match. Run again after a full build, with the extended new test and the two changed tests of Desktop's, all passed.

Not run: Windows, the full workspace.
