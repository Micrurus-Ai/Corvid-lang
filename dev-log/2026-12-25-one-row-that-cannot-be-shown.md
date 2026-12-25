# One row that cannot be shown

Readiness item 235, after item 227. [Proposal](../docs/proposals/one-row-that-cannot-be-shown.md).

**What was weak.** A page that formats a list answered `500` to everyone when one row's drawing stopped (an amount with more places than `"USD"` shows, a division by zero). The compiler now warns where an amount may not fit (#1227, #1304), but a value stored before a rule, or any other fault in one row, still took the page away.

**Decided.** `items.show_each(draw)`, where `draw` names a `calc` that gives `std:ui`'s `View` or a table's row (`List<View>`). A row whose drawing stops for a fault of its own is replaced by Corvid's mark, "This row could not be shown.", which `ui.table` draws as one cell across the table; the page answers `200`; the stop goes to the run's trace (host event `row_not_shown`: `position`, `of`, `calc`, `reason`) and one line on the server's standard error. The page never shows the value or the reason.

- Declared, not every list: showing part of a list is a decision with a consequence for the reader (no hidden defaults), and making every `for` go on past a stop would change what existing programs do. No existing program changes meaning.
- Only a calc: it only computes, so a row that stopped changed nothing and replay stops the same way. `try` still catches only outages.
- Only views: the mark stands in the row's place, so nothing is hidden; data that is not drawn goes through `map` and still stops loudly.
- What is caught is decided in one exhaustive function, `InterpErrorKind::is_the_rows_own_fault`: a fault in the row's computation yes; limits, a person's stop, outages, decisions and engine gaps no.
- An assistant reads actions' typed values, not drawn views, so it is given every row, the unformattable `1.005` included.

**Where things are.** The mark, the log line and the trace payload: `corvid_runtime::row_not_shown`, one place for both engines. Checker: `checker/shown_rows.rs` (`E0745` not a calc, `E0746` not a view; the misleading `E0206` "call it with `()`" is dropped for an agent's name given here). Interpreter: `interp/shown_rows.rs`. `std/ui.cor`'s `render_table` draws the marked row across the table; a runtime test keeps the marker text in step with `std:ui`. The expense tracker draws its rows with `show_each`.

**Narrowed, and scheduled** on the backend and AI roadmap: native code refuses `show_each` by name (`native_builtin_gaps.txt` lists it for each list probed; the native half is described in the proposal for the native session); the record names the row's place, not its table key, because the compiled program carries a table's key columns only inside table operations; a lambda is not taken yet.

## Tested

- `corvid-cli --test one_row_that_cannot_be_shown`: passes. `corvid serve` answers `200` with rows one and three and the spanning mark between them, the trace has `row_not_shown` with position 2 of 3, `amount_row` and the "formatting never rounds" reason, the log has the line, the same list drawn with `map` answers `500`, and `corvid build` is refused naming `show_each`. Seen failing first with the catch switched off: `500 handler_failed`.
- `corvid-driver --test a_row_is_drawn_by_a_calc_that_gives_a_view`: 3 pass. Seen failing first: before the method was in the table, `E0240` "`List<String>` has no method `show_each`".
- `corvid-driver --test native_builtin_inventory` (with the probe taught to write a calc giving a view, and the five refusals listed), `--test book_snippets_compile`: pass.
- `corvid-driver --lib error_reference`: 6 pass; `docs/reference/errors.md` regenerated. `docs/reference/functions.md` regenerated.
- `cargo check --workspace`: clean. `corvid-runtime --lib row_not_shown`: 3 pass. `scripts/launch_check.py --on-a-pull-request`: every gate passes.
- `corvid-cli --test pages_look_good_by_default`: 2 pass. `--test examples_gallery`: 5 pass (the expense tracker among them), 1 fails: `the_text_api_computes_its_statistics_through_a_python_library`, which needs a Python library not set up on this WSL machine and fails the same way without this change; CI runs it.

## Not tested

- The built server's page: native code does not run `show_each` yet, so the test holds the refusal; its comparison switches on when the build succeeds.
- The rest of the workspace's tests run in CI only.
- In a browser with a screen reader: the mark is plain text in a table cell, which the page-look tests do not drive.
