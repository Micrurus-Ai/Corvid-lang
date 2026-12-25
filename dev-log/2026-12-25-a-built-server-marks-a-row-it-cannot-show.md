# A built server marks a row it cannot show

The native half of `show_each` ([proposal](../docs/proposals/one-row-that-cannot-be-shown.md), slice 2; readiness item 235). #1308 built the interpreter's half, and a built server refused the program by naming `show_each`. Now a built server and `corvid build` draw the same page as `corvid serve`. They give the mark in the row's place, put the same `row_not_shown` event in the run's trace and write the same line to the log.

## How it runs

`list.show_each(draw)` becomes a loop the compiler adds, as `map`'s does, which draws each item through a function of its own (`crates/corvid-codegen-cl/src/shown_rows.rs`):

```text
loop(list):                      row(item, position, of):
    result = []                      drawn = draw(item)        # checked
    of = list.length()               if a stop is held:
    position = 0                         return <Corvid's mark>
    for item in list:                return drawn
        position += 1
        result.append(row(item, position, of))
    return result
```

- **The row's function opens a row scope** as it begins (`corvid_row_scope_begin(position, of, calc)`) and closes it at each return (`corvid_row_scope_end`), the way an agent's trace frame is entered and left. Inside the scope a stop in pure code is held, as it is inside a library's call: `library_lock::holds_stops()` is "in a library call, or drawing a row".
- **The calc, and every function it reaches** through a call or a function named as a value, is compiled with the tests a library's code has after each operation that can stop (`shown_rows::held_functions`, read by `OutagePlan::holds`). A held stop therefore unwinds by ordinary returns, with every reference count exact; there is no `longjmp`. The plan now answers "does this agent hold its stops" for the agent being planned, expanded or lowered (`OutagePlan::within`), not once for the whole build.
- **The row's function gives the mark** as IR: a `View` holding `corvid_runtime::row_not_shown::mark_html()`, the same markup the interpreter draws, or a table's row holding that one view. Closing the scope takes the held stop and records it through `corvid_runtime::row_not_shown::record`, the function the interpreter records with.

## Decided here

- **No `corvid_row_not_shown` entry.** The proposal planned one runtime entry that records and returns the mark. Building the mark in IR instead means no native code builds a `View` by hand: the record's layout, counts and destructor come from the one rule every record has. And recording when the scope closes needs no second call. The scope carries the row's place, length and calc.
- **The interpreter's words for why a row stopped.** The interpreter records an arithmetic failure as "arithmetic error: division by zero". That covers `Int`, `Float`, `Decimal`, currency, time and number-method failures. Native code held them as the line a stopped program prints. The held failure now carries the interpreter's words (`Held::reason`), from one function both engines call (`corvid_runtime::arithmetic_error::reason`). A list read past its end, and the other faults whose sentences the engines already share, are recorded as that sentence.
- **Outside a row, a held calc stops as before.** The arithmetic entry held code calls, `corvid_library_arithmetic_failed`, now takes the line. Inside a library call or a row the held text is unchanged, as a library's host has always read it. Anywhere else the program stops with ", at line N", as code that does not hold always stopped. So a calc that `show_each` also draws, called on its own, prints exactly what it printed before.
- **A call-depth stop is not the row's.** The interpreter counts nesting too deep as a limit, not a fault of the row (#1309). A built program, which counts calls the same way since #1310, now holds the limit inside a row too (`fail_limit`), so the 10,000 nested calls unwind by ordinary returns. Each agent a row reaches tests for it as it begins (`OutagePlan::tests_on_entry` asks `holds_in`, not only a library build). The held failure is marked as not the row's own (`Held::rows_own`). When the row's scope closes, the program stops with it, as the interpreter stops the run. Inside a library's call it stays held and unwinds to the host.

## Found on the way

- **`one_row_that_cannot_be_shown.rs` accepted a crash as the refusal.** Its built-server branch passed when the build failed with a message naming `show_each`. A compiler panic does name it, and my first build panicked while that test passed. The branch is gone: the built server must build, and the test now compares its page, its trace event and its log line with `corvid serve`'s.
- **A function a row reaches carries a library's tests wherever it is called.** `std:ui`'s `inline_text` and `escaped`, drawn in a row, test the slot after each operation that can stop, in every caller, not only in rows. The cost is one load and a branch per such operation, and it has not been measured. Filed as readiness item 324; the function-value case below as 326.

## Tested

- `crates/corvid-cli/tests/a_row_that_cannot_be_shown_is_marked_alike_on_both_engines.rs` (new) runs each case with `corvid run --target interpreter` and `--target native` and compares the two:
  - a division by zero two calcs deep in row 2 of 3: the same page with the mark between rows 1 and 3, and the same log line;
  - a list read past its end in a row: the same page and log;
  - the same calc called outside a row: both stop with exit 1, and native prints `corvid: runtime error: division by zero, at line 5` as before;
  - the list drawn with `map`: both fail whole;
  - a recursion in row 2 of 3 that nests 20,000 calls: both stop with exit 1, say the calls nested more than 10,000 deep, and mark no row. Without the change to `call_depth::enter` and `tests_on_entry`, native marked the row and answered the page while the interpreter stopped.
  
  Before the reason change, the first case's log lines differed ("division by zero" against "arithmetic error: division by zero").
- `crates/corvid-cli/tests/one_row_that_cannot_be_shown.rs`: the built server answers `200` with the same page, the same `row_not_shown` payload and the same log line as `corvid serve`, and `/whole` answers `500` on both. Before the reason change, the payloads differed for the Decimal formatting fault.
- `crates/corvid-driver/tests/native_builtin_inventory.rs` with the `show_each` lines removed from `native_builtin_gaps.txt`: every list type's `show_each` builds natively.
- The unit tests in `shown_rows.rs` and `ffi_bridge/row_scope.rs`, codegen `--lib` (78), and the suites listed in the pull request.

## Not tested

- Reference counts exactly balanced after a held row: the unwinding is the library's, held by its tests, and no leak counter was read for a page.
- A function value carried inside an item and called by the calc. Its body is not compiled to hold, so a stop in it ends the request rather than marking the row. No test was written for it.
- The cost noted above.
