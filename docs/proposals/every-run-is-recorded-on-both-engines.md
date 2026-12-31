# Every run is recorded on both engines

**Status:** proposed 2026-12-31, revised the same day after Desktop's reading. Native session. Built after the launch: it widens what the two engines agree on and loses nobody data or money. It also waits on one change pc has open to `corvid-codegen-cl/src/lowering/entry.rs`, a warning at start for a Python module the machine lacks.

## The problem

A built program that calls nothing in the runtime records no trace. The interpreter records every run:

```corvid
agent main() -> Bool:
    return true
```

`corvid run --target interpreter main.cor` leaves `target/trace/run-….jsonl` with a header, the run's start and its end (`ok: true`, `result: true`). `corvid run main.cor`, which builds this program as native code, leaves nothing, though `corvid run` names a file for it to record in. So the default command gives a person no trace for `corvid replay` to read and no record of what the program answered. Whether a run is recorded depends on whether the program happens to call a model, a tool or a table.

The both-engines check counts these: 29 of its programs record a trace on the interpreter and none in native code, so their traces are never compared.

The cause: code generation starts the runtime only when the program uses it (`ir_uses_runtime`), and a built program's trace is written through the runtime's tracer. No runtime means no tracer.

## The design

A built program records its run whether or not it uses the runtime. When it does not, it starts only the tracer, not the runtime:

- **Same rules for where, from the same function.** The tracer is opened by `build_tracer_from_env_or_default`, the function a built program that uses the runtime opens its tracer with today. Its rule is:
  - `CORVID_TRACE_DISABLE=1` records nothing.
  - `CORVID_TRACE_PATH` names the one file. `corvid run` sets it for the built program it starts, so under `corvid run` the run is recorded beside the interpreter's runs.
  - Otherwise the program's `traces:` block decides. With no block, nothing is recorded. With one, the run is recorded under its location and kept for its `keep:`.

  So **a built program started on its own, with no `traces:` block, still records nothing**, as it does today whether or not it uses the runtime. A small tool somebody built and handed out writes no file of its arguments and answer into the folder it runs in. Only `corvid run`, which names the file, and a program that declares `traces:` record it. There is no second copy of the rule.
- **Where the file cannot be made.** The same function decides, as for every built program today. Under `corvid run` the driver makes the trace folder before it starts the program, and says so by name if it cannot. A declared `traces:` location that cannot be opened is refused by name at start, as `corvid serve` refuses it. A program that calls nothing gains no new way to fail: it fails where a program that uses the runtime already fails, with the same words. Slice 1 has a test with a read-only folder.
- **How such files are cleared.** By the rule that clears them today. A declared `traces:` block deletes traces past its `keep:` at start. `corvid run`'s folder is the one the interpreter's runs already fill. Nothing new piles up anywhere a program did not ask to record.
- **Same events.** The header, the run's start with its agent and arguments, each agent's start and end, and the run's end, with its answer or the words it stopped with. These are the events a recorded built program writes today (`native_trace`, `agent_frames`), and the interpreter writes the same.
- **No async runtime.** The tracer writes synchronously (`Tracer::open_path`, `JsonlTraceWriter`), so recording needs neither the tokio runtime nor the bridge. A program that calls nothing starts no more than the trace file.

How native code does it:

- `native_trace` reads the tracer through one accessor. It returns the bridge's tracer when the runtime started, and otherwise a tracer opened alone at start.
- Code generation's start, `emit_runtime_start`, calls a new `corvid_trace_start` when `ir_uses_runtime` is false. That function opens the tracer by the same rule `corvid_runtime_init` uses.
- The calls that write the run's start, its agents and its end are emitted for every program, not only for one that uses the runtime.

## The three tiers

- **Backend.** A built command-line program, the smallest kind there is, is recorded like any other. `corvid replay` reads it, and so does test-from-traces.
- **Interface.** Nothing new. A served program already starts the runtime.
- **AI.** A coding assistant that asks what a run answered reads the run's trace. That trace is now there for every run, not only for runs that happened to call the runtime.

## Alternatives considered

- **The interpreter records nothing for such a program.** Rejected. Every `corvid run` is recordable today on the interpreter, and `corvid replay` and test-from-traces rely on it. Taking that away to make the engines match would weaken both.
- **Start the whole runtime for every program.** Rejected. It adds the async runtime and the bridge to the start-up of a program that needs neither, to write a few lines to one file. #1715 measures start-up, and nothing that cost buys would be lost by opening only the tracer.
- **Record only when asked.** Rejected. Whether a run is recorded would then depend on a flag on one engine and not the other: a hidden default.

## Cost

One file is created and a few lines are written per run, as on the interpreter. Slice 1 measures a built program that calls nothing, with recording on and with `CORVID_TRACE_DISABLE=1`, over 10 runs each, and records the numbers in its dev-log.

## Slices

1. **A built program that calls nothing records its run where one that uses the runtime would.** `corvid_trace_start`, the one tracer accessor, the run's events for every program. `scripts/both_engines.py` then requires a trace on both engines wherever the interpreter records one, so the count above becomes 0 and stays there. That check is the one test that runs the same program on both engines and compares their traces.
2. **Widen.** Anything slice 1 finds still recorded on one engine alone, for example a library build's call, is listed on the backend list.

## Out of scope

- What a trace holds beyond the events above.
- A `traces:` policy for command-line programs: the existing rules apply.

## Stability

`docs/stability.md` asks what a correct program does that changes. Two things change, and both are what the person running it already asked for:

- **Under `corvid run`,** a run that left no trace now leaves one in the file `corvid run` names, as the same run does on the interpreter today.
- **A built program that declares `traces:` and calls nothing** now records where its block says. Today it records nothing, though its source asks it to record. The release notes name this under "what changed meaning".

What does not change:
- A built program started on its own with no `traces:` block writes nothing, as today. So this needs no new decision about what a handed-out program writes. Had the design recorded such a program, its arguments and answer would land in whatever folder it is run in, a change with a privacy consequence that would need the owner's written approval. It does not.
- `CORVID_TRACE_DISABLE=1` still records nothing.
- No program's answer changes.
- A trace written by a built program that calls nothing is read by every release that reads traces today, since its events are ones they already read.
