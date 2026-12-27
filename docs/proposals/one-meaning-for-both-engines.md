# Prove the two engines agree, and fix only what the proof finds

Status: slice 1 (the both-engines check) built, 2026-12-27. Slice 2 is planned. The refactors at the end are options, not plans: each is taken up only on the evidence named beside it.

## The gap

A Corvid program runs on an interpreter (`corvid run --target interp`, `corvid serve`, `corvid test`) and as native code (`corvid build`, `corvid run --target native`). AGENTS.md counts a feature as done only when both run it with the same result.

What already makes them agree: effects. Tables, models, tools, approvals, replay, Python and JSON run in `corvid-runtime`, which both engines call.

What is written twice, and so could drift:

- **Pure values.** Arithmetic and overflow (`corvid-vm/src/interp/expr.rs`; `corvid-codegen-cl/src/lowering/expr/binop.rs`, `overflow.rs`), string methods (`interp/expr.rs`; `ffi_bridge/strings.rs`, `runtime/strings.c`), lists (`value/cells.rs`; `runtime/lists.c`), maps (`indexmap`; `runtime/ordered_map.c`), equality, records, `match`, `try`.
- **The steps of a model call.** `corvid-vm/src/interp/prompt/*`; `codegen-cl/src/lowering/prompt.rs` with `ffi_bridge/prompt_exports.rs`.
- **What a stopped program says.** A few sentences come from one function (`arithmetic_error::reason`, `missing_map_key::sentence`); the rest are written where they are raised.

What proved agreement before this proposal: about 490 hand-written tests in `corvid-codegen-cl/tests/parity`, and tests in the driver and the CLI that run one program both ways. Each holds the case its author thought of. Nothing ran the programs Corvid shows people (the book, `examples/`, `tests/corpus`) on both engines: the book's programs ran on the interpreter only, and `corvid-differential-verify` compares effect profiles, not values.

A review of the code proposed moving the duplicated logic into shared functions. That is a large change to both engines for a risk nobody had measured. This proposal measures first.

## The plan

Two slices. Each ships alone.

### Slice 1: every program is run on both engines (built)

`scripts/both_engines.py --cli <corvid>` takes every program with `agent main(` from four places:

- the book and the README, found and set up by the book's own check (`launch_check.book_programs`, `book_runs.prepare_example`), so there is one extractor;
- `examples/`, each in a copy of its project, at its own depth with `std/` beside it, since examples import `../../std/rag`;
- `tests/corpus`;
- `tests/both_engines/programs/`, twelve programs written for this check: nine that stop on purpose (a division by zero, an overflow, an index past the end, a missing map key, a value outside its rule, calls nested too deep), and three that print many values of text, numbers, lists and maps, on input that is not ASCII, negative, or at the ends of `Int`. These are the operations each engine has its own code for.

Each program is run with `corvid run --target interp` and `corvid run --target native`, offline, with the stand-in model the book uses (`CORVID_TEST_MOCK_LLM`). Each engine gets its own fresh copy of the project, so a row one engine wrote is not there for the other. `--target native` asks the native scan, builds the program once and runs the binary. A program with a connector is run with `--mode mock`, the mode an offline run can choose; native code refuses that mode by name, so those programs are refusals.

It compares:

1. how the run ended (the exit status);
2. what it printed;
3. when both stopped, what each said it stopped for;
4. where both recorded a trace, its events, in order, without times, run ids, paths and timings. A program whose trace holds a call (a model, a tool, a table) must have a trace on both.

Three lists in `tests/both_engines/` hold what is not equal. Each line is `program: words`, held to its words:

| List | Holds | A new entry means |
| --- | --- | --- |
| `native_refusals.txt` | programs the native scan refuses, with the refusal | make native code run it, or list it |
| `no_answer.txt` | programs that end without an answer, with what they said: the ones that stop on purpose, and the ones an unattended run cannot finish (a tool with no implementation, an approval nobody gives, a missing table). Where native code built the program, both engines said the same | make it run offline, or list it |
| `known_differences.txt` | programs the engines disagree on, with the kind of difference | fix the engine that is wrong; a line here is a known defect |

A list may only shrink. A program that belongs on a list and is not there fails the check and prints the line to add. A line that no longer holds (the program now agrees, is refused for another reason, or is gone) fails the check and says to remove it. This is the pattern of `native_builtin_gaps.txt`.

It is one script and one CI job (`both-engines`, which waits for no other job). The job builds `corvid` and the native runtime library, then runs the check four programs at a time.

**Why a script and not a Rust test.** The book's extractor and set-up are Python (`scripts/book_runs.py`), and the rule is one copy. A Rust test would need a second extractor or would shell out to the first. The script runs the same commands a developer types, so it also proves `corvid run`'s own path: the scan, the build, the trace.

**What it does not cover yet** (each is on the roadmap as a widening):

- A server (a program with no `main`) and a `test` block. 172 files and listings have no `main`. `corvid test` is a tool and runs where it runs; servers are the larger gap, held today by the `…_alike_on_both_servers` tests.
- The binary `corvid build` makes, run on its own. `corvid run --target native` uses the same scan and code generator, but sets the trace's place itself.
- macOS and Windows. The job runs on Linux.
- Every kind of stop. Nine are written; a failed `try`, a spent budget, a refused approval inside a larger program and a model's unusable answer are held only where a book or example program happens to reach them.
- The trace of a program that calls nothing in the runtime: native code records none (see below), so there is nothing to compare. The check counts these programs on every run.

### Slice 2: `corvid run` says which engine ran, and `corvid check` says what will not build

Today `corvid run` asks the native scan (`native_ability.rs`). If the scan refuses, it runs the interpreter and says so in one line. If the scan passes and the code generator then refuses, the run fails with the code generator's error: a correct program does not run, because of a defect in Corvid. And the scan stops at the first reason, so a developer learns what a built program cannot do one `corvid build` at a time.

The rule:

1. **`corvid run` (no `--target`) always runs a correct program.** If the code generator refuses after the scan passed, the program runs on the interpreter, and one line says native code could not be made, that this is a defect in Corvid, and where to report it. The exit status is the program's.
2. **`--target native` stays strict.** It never falls back. Asking for native code and getting the interpreter would hide the very thing the flag asks about.
3. **The engine is said when asked.** `corvid run --show-engine` prints `engine: native` or `engine: interpreter (<reason>)` before the program starts. The trace's header already names its writer.
4. **`corvid check --native` lists every reason at once.** The scan gains a mode that collects every refusal, each with its place, and `corvid check --native` prints them as it prints errors. Without the flag `corvid check` says nothing about native code: a program meant for `corvid serve` is not wrong.

In a program:

```text
$ corvid check --native src/main.cor
src/main.cor:14:12: native code cannot run this yet: program calls tool `issue_refund`; pass `--with-tools-lib`
src/main.cor:31:5: native code cannot run this yet: a streamed connector response
2 places `corvid build` would refuse. `corvid run` and `corvid serve` run this program as it is.
```

Alternatives for the spelling: reporting it in every `corvid check` (noise for interpreter-only projects); `corvid build --dry-run` (a second way to say "check"); a warning code per reason (37 codes for one fact). `--native` matches `--target native`.

The both-engines check then calls the collect-all mode, and `native_refusals.txt` holds every reason for a program, not the first.

**Stability.** Rule 1 changes a failure into a run with a notice; nothing that worked changes. `--show-engine` and `--native` are new flags. No error code changes meaning.

## What the three tiers give

- **Backend.** The compiler knows, for every agent, whether native code can run it. Slice 2 shows that where the developer already looks.
- **Interface.** A page drawn by `corvid serve` and by a built server must be the same page. The check does not run servers yet; that widening is the one the interface gains from.
- **AI.** A trace is what an assistant, a replay and an eval read. Two of the differences slice 1 found are in the trace, not the answer: native code leaves out events the interpreter records. A coding assistant can read `corvid check --native` to know what a change does to a build.

## What slice 1 found

The run of 2026-12-27, on Linux; the counts are in that date's dev-log entry. Each difference, reduced:

| Difference | Smallest program | Where the fault is | State |
| --- | --- | --- | --- |
| `split("")` stops with two different sentences, and native code crashes after printing its own | `return "a,b".split(empty).length()` | both worded it | fixed here: one sentence, `corvid_runtime::string::EMPTY_SEPARATOR` |
| An arithmetic stop is worded two ways: `arithmetic error: division by zero` on the interpreter, `division by zero, at line 2` in native code. The same for remainder, overflow and `Float` division | `return 10 / (n - 1)` with `n = 1` | native leaves out `arithmetic_error::reason` and adds the line | listed (4 programs) |
| A native run that stops records no `agent_finished` and no `run_completed` | a prompt declared `-> Bool`, answered with text | native | listed (5 programs) |
| A program that calls nothing in the runtime records no trace in native code | `agent main() -> Bool: return true` | native (`ir_uses_runtime`, `lowering/entry.rs`) | counted on every run, not listed |
| A returned `Grounded<String>` prints as `Grounded("…", sources: […])` on the interpreter and as the bare text in native code | `tests/corpus/combined_all.cor` | to be decided: which form `corvid run` prints | listed (1) |
| A table operation that fails names the operation in native code (`` `table:Card.query`: database … ``) and not on the interpreter | a table read with no database file | to be decided | listed (2) |

Two things it showed that are not differences between engines:

- `examples/backend/audit_log` and `state_app` do not compile where they are: they import `./std/db`, which exists only where a driver test copies it.
- A built program that stops says what happened and not where. The interpreter shows the line and the source; native code shows the line for arithmetic only.

What it did not find matters as much. The three value programs print the same on both engines: case and trimming of non-ASCII text, `split` and `replace` with empty and overlapping patterns, slices past the ends, division and remainder of negatives, the ends of `Int`, how a `Float` is written, comparison of text and lists, a map's order after changes, and equality of records, lists and maps. Five of the nine stops say the same sentence on both. Every program that calls a model records the same events on both, up to a stop.

So every difference found is in what is said or recorded when a run ends, at the edge where each engine reports. None is a wrong value.

## Options if the check shows the engines drift

None of these is planned. Each names the evidence that would justify it and its cost.

### A. Pure value operations in one runtime function both engines call

As `number_methods`, `number_text`, `list_order` and `string::substring` already are. Strings would live in `corvid_runtime::string`, reached from native code by `ffi_bridge/strings.rs`, and `runtime/strings.c` would keep allocation and layout only. Lists and maps would follow, with `lists.c` and `ordered_map.c` keeping layout and the collector's view.

- **Evidence that would justify it:** the check, or option C, finds wrong values (not words) in one family more than once; or two fixes in a quarter have to be made twice, once per engine.
- **Cost:** a call across the boundary for each operation, where native code now runs a C function or inline instructions. Integer arithmetic and comparisons would stay inline in any case, with the interpreter as the reference. A change to `lists.c` or `ordered_map.c` touches reference counting and the collector, where a mistake is a crash or a leak, not a wrong answer.
- **Risk:** regressions in code that has 490 parity tests and no known wrong value; slower native programs in loops over strings and maps, which must be measured before and after.
- **Evidence so far:** none. The value programs agree, and the one difference in this family was a sentence.

### B. One source for what a stopped program says

Every stop's sentence written once in `corvid-runtime`, as `arithmetic_error::reason` is.

- **Evidence that would justify it:** stops that differ in words. Slice 1 found three kinds across seven programs: the `split` sentence (fixed), the four arithmetic stops, and the table operation's prefix. Five stops already share a sentence, each through a function in the runtime.
- **Cost:** small per sentence, and each can move alone, as the `split` one did here. A sentence is something tests and users' scripts may hold, so each move is checked against `docs/stability.md`.
- **Risk:** low. This is the cheapest option and the one the evidence supports. It need not be a project: fix each line of `known_differences.txt` as the `split` one was fixed, and add a stopping program to the check with each new kind of stop.

### C. Generated programs run on both engines, nightly

A generator of small pure programs (arithmetic, strings, lists, maps, records, `match`), each run on both engines, with a failing program shrunk and filed. `corvid-differential-verify` already has a fuzzer and a shrinker for effect profiles.

- **Evidence that would justify it:** it is itself the way to get evidence for option A. Take it up if hand-written programs keep finding value differences, or before a release that promises numeric results to a demanding user.
- **Cost:** the generator must only write programs with a defined answer, or it reports its own mistakes. A nightly job, and someone to read it.
- **Risk:** none to the engines.

### D. One runtime entry for a model call

Both engines hand the runtime a declared plan (the prompt, its clauses, its repair and retry) and the runtime runs it.

- **Evidence that would justify it:** the check finds a model call whose steps differ (events in another order, a retry one engine makes and the other does not). Slice 1 found none: every prompt program that runs records the same events on both, up to the stop.
- **Cost:** the largest of the four. The interpreter's path holds streaming, repair, calibration and budgets; moving it is a rewrite of a path that works. After launch, if at all.
- **Risk:** high, on the feature the launch leads with.

## Alternatives considered

- **Make native code the only engine.** The REPL, `corvid test`'s mocks, constant evaluation in the compiler and the playground need an interpreter, and 37 kinds of program do not build yet. It would remove features to remove a risk.
- **Make the interpreter the only engine and ship it inside built programs.** One meaning by construction, but a built program would carry the interpreter and run at its speed, and "a built program does not carry the interpreter" is a rule in AGENTS.md.
- **Refactor first, as the review proposed.** It spends the engines' stability on a risk that slice 1 has now measured as small for values.
- **Only more hand-written parity tests.** They hold what their author thought of. Every difference slice 1 found was in a program that already existed and was already tested on one engine.

## Owners

- The check, its lists and its CI job: the backend and AI session.
- Slice 2: the driver (`run.rs`, `native_ability.rs`) and the CLI: the backend and AI session. The scan calls into `corvid-codegen-cl`; the native session is told before it changes.
- Each line of `known_differences.txt` whose fault is in `corvid-codegen-cl` or `ffi_bridge`: the native session.
- Options A and D, if taken up: the interpreter and runtime side is the backend and AI session's; `corvid-codegen-cl`, `ffi_bridge` and the C files are the native session's.

## Out of scope

Changing either engine beyond the `split` sentence. Performance of native code. The WebAssembly target, which has its own parity harness (`corvid-codegen-wasm/tests/wasmtime_parity`).
