# Turning traces off turns them off everywhere

Found beside readiness item 685. `docs/guides/observability.md` said `CORVID_TRACE_DISABLE=1` turns recording off and `CORVID_TRACE_PATH` names the file one run writes. Only native code read either. Someone who set the first to keep personal data off the disk still had it in `target/trace`. Issue #1596.

**One rule.** `corvid_runtime::trace_switch::Recording::from_environment` reads the two variables and says off, in this file, or as usual. The native entry had its own reading of them, which is gone. The callers are the native entry (`ffi_bridge/tokio_handle.rs`), `corvid run` on both engines and `corvid act` (`corvid-driver/src/run.rs`), `corvid test` and `corvid eval` (`source_runtime.rs`), the job workers on both engines (`corvid-vm/src/jobs.rs`, `native_jobs.rs`), `corvid serve` (`request_traces.rs`) and `--record` (`answers_cmd.rs`). A test reads the commands' sources and refuses a trace opened any other way.

**What wins.** Off, then the named file, then the program's `traces:` block or the command's own folder. The native side already did this, also for a server whose program declares a folder, and the [lineage proposal](../docs/proposals/lineage-from-runs.md) had written it down, so `corvid serve` now does the same.

**Which values.** `1` is off. `0`, an empty value and no value record as usual. Anything else is refused as the command starts. Three choices were weighed. Leaving `true` as "not 1" records the person who meant "off". Taking `true` as `1` reads well here, but the same setting on any earlier release records without a word, so it teaches a spelling that fails silently. Refusing costs one restart and nobody is recorded by mistake. `0` is let through because the variable's name makes it plain, and it is what a script that switches between two values writes. An empty `CORVID_TRACE_PATH` is refused too: native code lost such a run without saying so.

**A named file and more than one run.** A built server gives each request a process of its own, and each added to the named file. It also removed the file: the runner a server starts to check itself is not a run, and what is not a run takes its trace away, here the whole file with every run before it. A named file is now never removed. `corvid serve` and the job workers add to it in the same way. A check that is not a run may leave its header line in the file.

**Job workers.** With a named file, a compiled job runner recorded every job, `@replayable` or not, because the variable reached its process; the interpreter recorded none there. Both record every job in it now.

**What needs a trace.** `corvid run --live --record`, `corvid test --from-traces --promote`, `corvid verify` and `corvid-shadow start` read the trace of a run they make. With recording off they refuse first, in one sentence made in one place. `--record` reads the project's `.env` before it decides, as the run does. With a named file it reads that file, and only the last run in it; before, on native code, it took the newest file of `target/trace`, which was some earlier run.

**Not changed.** What `traces: none` covers. The first-app chapter and the guide now say it is about the program you serve or build, and what the local commands keep.

