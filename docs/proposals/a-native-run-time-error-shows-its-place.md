# A native run-time error shows its place as the interpreter does

**Status:** built 2026-12-28, for readiness item 724. No grammar changes.

## What is wrong

```
$ corvid run src/main.cor --target interp
error: arithmetic error: modulo by zero
 --> src/counting.cor:2:12
  |
2 |     return n % d
  |            ^^^^^

$ corvid run src/main.cor --target native
corvid: runtime error: modulo by zero
```

The error is in an agent of the imported module `counting`. A built program names no file and no line. Code generation gives a run-time error a line only when the agent belongs to the root file (`runtime.line_known`), because the only table of lines it has is the root file's. Even in the root file, a built program prints one line, `corvid: runtime error: modulo by zero, at line 3`, where the interpreter prints the file, line, column and the source line.

A failed call already does better. Code generation writes the interpreter's own place lines for the call into the binary (`emit_call_place`, from `ProgramSources::place_of`, which knows each agent's own file since 623), and the runtime prints `error:`, what failed, then those lines (`outage::shown_at`). A call that fails reads the same on both engines, in a module or in the root file.

## The design

A run-time error takes the same path a failed call takes.

- Every export that takes `line: i64` today now takes a place: the address and length of the static text `emit_call_place` writes for the operation's span, or null and 0 when there is none. These are `corvid_runtime_fail`, `corvid_list_bounds_error` (which took no line before), `corvid_library_arithmetic_failed`, the float and number-method stops in `number_method_exports.rs` and the range stops. `emit_call_place` already returns null when the compiler has no sources or the agent is one it made, so that rule stays in one place.
- The runtime prints a stop with a place as the interpreter prints a run error: `error: ` and the interpreter's words for it, then the place. Without a place it prints the line it prints today without a line, `corvid: runtime error: ...`.
- The interpreter's words for an arithmetic error are `arithmetic error: <sentence>`. The runtime already holds each sentence (`arithmetic_failure`, `number_methods`). The prefix is the interpreter's `Display` for that error kind; the runtime cannot link the interpreter, so the prefix is a constant beside the sentences, and a test runs each case on both engines and compares the lines.
- A failure held inside a library's call or a row keeps the words its reader has always had, as `shown_at` keeps them. Nothing changes there.
- `runtime.line_known`, `line_starts` and `line_of` are no longer read by code generation for these sites. They go if nothing else reads them.

So a built program prints, for the example above:

```
error: arithmetic error: modulo by zero
 --> src/counting.cor:2:12
  |
2 |     return n % d
  |            ^^^^^
```

## Alternatives considered

- **`at src/counting.cor:2:12` on the one line a built program prints today.** It names the place but keeps two forms of the same error, one per engine. Corvid already prints the interpreter's form for a failed call, so a second form would be a second copy of how an error is shown.
- **A table of places indexed by a number.** The binary carries one static string per site either way. The address and length are what the call path already passes, and the runtime already reads them (`static_place`).
- **Keep `at line N` for the root file and add the file for a module.** It still differs from the interpreter, and differs between two agents of one program.

## Using all three tiers

- **Backend.** A built server's log carries what its runner printed. A runner that stops prints the same lines `corvid serve` prints for the same error.
- **Interface.** Nothing changes in what a page shows; a stopped request is answered as today.
- **AI.** A coding assistant reading a failure from a built program gets the file and line it needs, in the form it already reads from `corvid run`.

## Stability

The wording of a run-time error a built program prints changes: `corvid: runtime error: modulo by zero, at line 3` becomes the interpreter's lines. `docs/stability.md` lets wording improve, and the first line a program prints still starts with `error:` exactly as the interpreter's. The exit status does not change. The release note shows the old and the new side by side.

Tests that hold `, at line N` (five files, nine lines: `float_arithmetic_always_stops`, `native_run_time_errors`, `typed_json_e2e`, `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines`, `a_root_agent_keeps_its_own_file_on_both_engines`) change to compare both engines' lines. The last two are Desktop's; Desktop is told before they change.

## Slices

One slice: the exports, code generation's call sites, the runtime's printing, the tests, and one new test, `a_run_time_error_shows_its_place_alike_on_both_engines`, which stops a program in a root agent and in an imported agent for each kind (division, modulo, overflow, a float that is not a number, `abs` of the smallest Int, a range too large) on both engines and compares the lines.

## Out of scope

- Readiness 726, a refusal placed by an agent's name, is its own item.
