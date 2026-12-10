### `corvid replay` finds its program and says where a run left the trace (market readiness 21)

**Why.** Two things met in the quickstart's replay step:

- Every replay needed `--source`. The trace header has had a `source_path` field since schema version 2 and `corvid replay` has read it, but no recorder ever wrote it. The `--model` and `--mutate` modes refused without `--source` whatever the header said, with a message promising the flag would become optional "once `SchemaHeader.source_path` is populated at record time".
- A divergence printed the recorded event in Rust's debug form: `expected LlmCall { ts_ms: ..., run_id: "...", prompt: "...", model: Some(...), ... }`.

**What changed.**

- **The trace names its program.** `corvid run` writes `source_path` in the header, on both tiers. The interpreter's runtime is given it by `interpreter_runtime`; a compiled run is told it through `CORVID_TRACE_SOURCE`, beside the `CORVID_TRACE_PATH` it is already given.
- **The path is the way from the trace to the source** (`../../src/main.cor`), from one function, `source_for_trace`. A project that is moved, or sent to someone with its traces, still replays, and a trace holds no path of the machine that made it. Across drives, where no such way exists, it is the full path. `corvid replay` already read either form.
- **Every mode finds the program the same way:** `--source`, or the header. `--model` and `--mutate` use the one resolver plain replay had.
- **The divergence message.** `ReplayDivergence` now reads: the step, the line of the trace, the kind the trace recorded next, what the run did, and the recorded event as the trace file writes it, without the time and run id every event carries, cut at 400 characters.
- **The missing-source message** no longer names an internal type: it says the trace does not name its program and gives the command with `--source`.

**Design.** A relative path was chosen over an absolute one because a trace is something people attach to a bug report: it should not carry a home directory, and it should keep working after a move. `--source` stays, for a trace that names nothing and for replaying against another copy.

**Not covered.** A compiled binary run on its own (not through `corvid run`) records under the program's `traces:` and still names no program, since it has no source beside it. `corvid serve` and job traces are unchanged for the same reason: their replay commands are given the source. The book says when `--source` is needed.

**Three tiers.** One timeline across tiers is the organizing principle; a trace that names its program is what lets any tool open the run with its source, with nothing typed.

**Tested.** CLI tests on a new project: an interpreter run and a default (native) run each name `../../src/main.cor`; the trace replays from the project, from elsewhere, and after the project is moved; a changed program gets the new message with no debug form in it; a trace with no named program says what to pass, and `--source` then works. A unit test covers the message and the cut. Three older unit tests held the old rule (the two modes always demanding `--source`) and now use a trace that names no program. Not run against the old code.
