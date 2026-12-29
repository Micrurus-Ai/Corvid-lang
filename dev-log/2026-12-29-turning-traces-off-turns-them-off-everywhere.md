# Turning traces off turns them off everywhere

Found beside readiness item 685. `docs/guides/observability.md` said `CORVID_TRACE_DISABLE=1` turns recording off and `CORVID_TRACE_PATH` names the file one run writes. Only native code read either. Someone who set the first to keep personal data off the disk still had it in `target/trace`. Issue #1596.

**One rule.** `corvid_runtime::trace_switch::Recording::from_environment` reads the two variables and says off, in this file, or as usual. The native entry had its own reading of them, which is gone. The callers are the native entry (`ffi_bridge/tokio_handle.rs`), `corvid run` on both engines and `corvid act` (`corvid-driver/src/run.rs`), `corvid test` and `corvid eval` (`source_runtime.rs`), the job workers on both engines (`corvid-vm/src/jobs.rs`, `native_jobs.rs`), `corvid serve` (`request_traces.rs`) and `--record` (`answers_cmd.rs`). A test reads the commands' sources and refuses a trace opened any other way.

**What wins.** Off, then the named file, then the program's `traces:` block or the command's own folder. The native side already did this, also for a server whose program declares a folder, and the [lineage proposal](../docs/proposals/lineage-from-runs.md) had written it down, so `corvid serve` now does the same.

**Which values.** `1` is off. `0`, an empty value and no value record as usual. Anything else is refused as the command starts. Three choices were weighed. Leaving `true` as "not 1" records the person who meant "off". Taking `true` as `1` reads well here, but the same setting on any earlier release records without a word, so it teaches a spelling that fails silently. Refusing costs one restart and nobody is recorded by mistake. `0` is let through because the variable's name makes it plain, and it is what a script that switches between two values writes. An empty `CORVID_TRACE_PATH` is refused too: native code lost such a run without saying so.

**A named file and more than one run.** A built server gives each request a process of its own, and each added to the named file. It also removed the file: the runner a server starts to check itself is not a run, and what is not a run takes its trace away, here the whole file with every run before it. A named file is now never removed. `corvid serve` and the job workers add to it in the same way. A check that is not a run may leave its header line in the file.

**Job workers.** With a named file, a compiled job runner recorded every job, `@replayable` or not, because the variable reached its process; the interpreter recorded none there. Both record every job in it now.

**What needs a trace.** `corvid run --live --record`, `corvid test --from-traces --promote`, `corvid verify` and `corvid-shadow start` read the trace of a run they make. With recording off they refuse first, in one sentence made in one place. `--record` reads the project's `.env` before it decides, as the run does. With a named file it reads that file, and only the last run in it; before, on native code, it took the newest file of `target/trace`, which was some earlier run.

**Not changed.** What `traces: none` covers. The first-app chapter and the guide now say it is about the program you serve or build, and what the local commands keep.

**Found, not fixed here.** With `[jobs] run = "native"`, a job of an agent that is not `@replayable` is recorded in the program's `traces:` folder; on the interpreter it is not recorded. The guide says so. With recording off, or in a named file, nothing deletes the traces past `keep:` that are already in the declared folder. `corvid act`, `corvid serve` and the job workers do not read the project's `.env`, which `corvid run`, `corvid test` and `corvid eval` do, so a switch written there covers some commands and not others. A `CORVID_TRACE_PATH` that cannot be written, such as a folder, records nothing and says nothing.

**Which promise.** [What may change](../docs/stability.md), "What is not covered": behaviour that contradicts the reference is a bug, is fixed, and is in the release notes. The notes are in [`next-turning-traces-off`](../docs/releases/next-turning-traces-off.md), with how to delete what was recorded.

**Three tiers.** One reading of the switch covers the commands, the server and what is built. A page and an assistant's call are requests of the server, so they follow it.

**Proof.** `crates/corvid-cli/tests/turning_traces_off_turns_them_off_on_every_command.rs` runs one program ten ways: `corvid run` on each engine, the built program, `corvid test`, `corvid eval`, `corvid act`, a job on each engine, `corvid serve` and a built server. For each it looks through the project for a text that was passed in: found with nothing set, found nowhere with recording off (alone and with a file named too), found only in the named file, and refused with `true`. It failed before the change, on the code of `main`, and so did the refusals, the test that reads the sources, and the shadow daemon's.

**Not tested.** `corvid schedule run` is not run by itself here; it builds the worker `corvid jobs run` does. A compiled library reads the same rule and is covered by its older tests, not by this one. A refused webhook delivery written to a named file was not run on either server.
