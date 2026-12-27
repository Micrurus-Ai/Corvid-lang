# Every program is run on both engines

Slice 1 of [prove the two engines agree](../docs/proposals/one-meaning-for-both-engines.md).

## What was there

A Corvid program runs on the interpreter and as native code. That the two agree was held by about 490 hand-written parity tests and by tests that run one program both ways. Nothing ran the programs Corvid shows people on both engines: the book's programs ran on the interpreter only (`scripts/book_runs.py`), and `examples/` and `tests/corpus` on neither as a set.

A review of the code proposed moving the logic the engines each have a copy of (strings, lists, maps, equality, the steps of a model call) into shared functions. The owner's answer: do not refactor the engines on a review's say-so; prove whether they agree, and fix what the proof finds.

## What changed

`scripts/both_engines.py --cli <corvid>` runs every program with `agent main(` from the book and the README, `examples/`, `tests/corpus` and `tests/both_engines/programs/` with `corvid run --target interp` and `corvid run --target native`, each engine in its own copy of the project, offline, with the stand-in model. It compares how each run ended, what it printed, what each said when both stopped, and, where both recorded a trace, its events without times, run ids, paths and timings.

Three lists in `tests/both_engines/` hold what is not equal, each line `program: words`, each held to its words and allowed only to shrink: `native_refusals.txt`, `no_answer.txt`, `known_differences.txt`. A program that belongs on a list and is not there fails the check and prints the line to add; a line that no longer holds fails it and says to remove the line.

`tests/both_engines/programs/` holds twelve programs written for the check: nine that stop on purpose and three that print many values of text, numbers, lists and maps.

The CI job `both-engines` builds `corvid` and runs the check. It waits for no other job, and runs for a change to documentation too, since it reads the book.

The book's programs come from the book's own check: `launch_check.book_programs` yields what `check_book_examples` walked, and `book_runs.prepare_example` holds the set-up `run_example` did. One extractor, one set-up. That commit moves code and changes nothing.

`split("")` now stops with one sentence on both engines, `corvid_runtime::string::EMPTY_SEPARATOR`. The interpreter called it a type mismatch; native code printed its own words and then returned a null list, which crashed the program (`Illegal instruction`). Native code now stops through `runtime_trap`, as every other run-time error does.

## What the check found

80 programs with a `main`: 15 in the book and the README, 31 in `examples/`, 22 in `tests/corpus`, 12 written for the check. 172 more files and listings have no `main` (servers, `test` blocks, modules) and are not run yet.

| Outcome | Programs |
| --- | --- |
| The same answer, ending and trace on both engines | 46 |
| End without an answer | 14 |
| Native code refuses to build it | 8 |
| The engines differ | 12 |

Of the 14 with no answer: 5 stop on purpose and say the same sentence on both engines; 2 do not compile where they are; 7 need a tool's implementation, an approval or a browser, and native code refuses those 7 as well. Of the 8 refusals: 5 are connectors in `mock` mode, 2 call a tool with no library given, 1 builds a `Page`. 28 programs record a trace on the interpreter and none in native code.

The 12 differences are five defects:

1. **An arithmetic stop is worded two ways** (4 programs). `10 / (n - 1)` with `n = 1`: `arithmetic error: division by zero` on the interpreter, `division by zero, at line 2` in native code. The same for remainder, overflow and `Float` division.
2. **A native run that stops does not record that it stopped** (5 programs). The interpreter's trace ends with `agent_finished` and `run_completed`, both `ok: false`; native code's ends at the event before the stop.
3. **A failed table operation is named in native code only** (2 programs): `` `table:Card.query`: database `projects`: … `` against ``database `projects`: …``.
4. **A returned `Grounded<String>` is printed two ways** (1 program): `Grounded("readyready", sources: [derived:add])` on the interpreter, `readyready` in native code.
5. **`split("")`** was the sixth, and is fixed here.

And three things that are not differences between two runs the check compares:

- Native code records no trace for a program that calls nothing in the runtime (`ir_uses_runtime` in `lowering/entry.rs`).
- A built program that stops says what happened and not where, except for arithmetic.
- `examples/backend/audit_log` and `state_app` import `./std/db`, which exists only where `corvid-driver/tests/stdlib.rs` copies it.

What agreed: every value. The three value programs print the same text on both engines (case and trimming of non-ASCII text, `split` and `replace` with empty and overlapping patterns, slices past the ends, division and remainder of negatives, the ends of `Int`, how a `Float` is written, comparisons, a map's order after changes, equality of records, lists and maps). Five of nine stops say the same sentence. Every model call records the same events, up to a stop.

So the engines drift where each reports how a run ended, not in what a program computes. That is the evidence the proposal's options wait for: it supports fixing sentences one at a time, and gives no reason to move value operations or the model call.

Each defect is a `- [ ]` item on the backend and AI roadmap. Those in `corvid-codegen-cl` and `ffi_bridge` are the native session's; this change touches `ffi_bridge/strings.rs` for the `split` sentence only.

## Decisions

- **A script, not a Rust test.** The book's extractor and set-up are Python, and the rule is one copy. The script runs the commands a developer types, so it also proves `corvid run`'s own path.
- **`corvid run --target native`, not `corvid build` and the binary.** It asks the scan, builds once and records the trace where the interpreter does, so the two traces can be compared. The binary run on its own is a widening on the roadmap.
- **Each engine gets its own copy of the project.** The first version ran both in one folder, and a table's rows written by the interpreter were there for native code: the book's tables program "differed" for that reason alone.
- **A difference is held by its kind, in words that do not change from run to run.** The first version held a program's name only, so a program listed for one difference could gain another unseen.
- **Traces are compared where both engines record one.** Native code records no trace for a program that calls nothing in the runtime. Listing every such program would make anyone who adds a small example to the book add a line to a list of defects. The check requires a trace on both when the trace holds a call, prints how many programs it leaves uncompared, and the gap is on the roadmap.
- **A program that stops alike on both is listed with its sentence** in `no_answer.txt`, so the list also pins what a stop says.
- **Programs written for the check.** The book and the examples reach few stops and little non-ASCII text. Twelve small programs put the question the proposal's options turn on directly: do values differ, do stops differ.
- **No option of the proposal is on the roadmap.** Slice 2 (`corvid run`'s engine choice, `corvid check --native`), the widening of the check and each difference found are.

## Tested

- `scripts/both_engines.py` on Linux (WSL), against a `corvid` built from this branch: 80 programs, the counts above, no complaint against the three lists. 392 seconds, four programs at a time, on a four-core machine that was also building for three other sessions. Most of the time is linking each native program against the debug runtime library.
- The same check in CI (`both-engines`, GitHub's Linux runner), from a clean checkout: it passed against the same lists, so the lists do not depend on this machine. The check took 4 minutes 32 seconds there, and the job 7 minutes 27 seconds with the build.
- `scripts/test_both_engines.py`, 11 tests, no program run: what counts as a difference and its words; a trace compared without times, ids, paths and moments; a stop read without each engine's prefix; a new entry, a stale line and a changed reason each fail; the book's programs are the ones the book's check yields; an example is laid out at its own depth with `std/` beside it.
- `scripts/test_book_runs.py` (5), `scripts/test_launch_check.py` (44) and `scripts/test_merge_queue_checks.py` (5) pass after the refactor and the new job.
- The `split` sentence: `tests/both_engines/programs/empty_separator.cor` was in `known_differences.txt` with the two old sentences when run with a `corvid` built before the fix, and is in `no_answer.txt` with the one sentence when run with this branch's.
- `string_search_split_and_replace_agree_across_targets` (`corvid-cli`) and `split_with_empty_separator_traps` (`corvid-driver`) pass on Linux with the fix.

## Not tested

- The `corvid-cli` test was not run before the fix to see it fail. That it would have is known from the check: before the fix the interpreter's stop did not hold the sentence the test now asks both engines for.
- The rest of the workspace's tests, locally. CI runs them.
- macOS and Windows: the check has run on Linux only.
- A library build (`--target=cdylib`) that splits on an empty separator: the held error now carries the new sentence, by the same call as before; no test runs it.
- Servers, `test` blocks and the binary `corvid build` makes run on its own: the check does not cover them yet (on the roadmap).
