# A built run's trace is named for its run

**Date:** 2026-12-17

## What was wrong

`corvid run` records a built program's run under the project's
`target/trace`, naming the file with a fresh run id and handing the binary
the path (`CORVID_TRACE_PATH`). The binary then made a second fresh id for
the run itself (`Tracer::open_path(path, fresh_run_id())`). So the file was
`run-…-b9e3437a.jsonl` and the run inside it `run-…-6250c39c`, and
`corvid observe list` named a run that matched no file. An interpreter run's
file and id agree.

It showed once a program that reads and writes a table started running
natively under `corvid run` (#809): `lineage_from_runs.rs::observe_lists_and_shows_a_real_run`
failed on CI.

## The fix

`corvid run` makes one id, names the file with it, and passes it beside the
path as `CORVID_TRACE_RUN_ID` (`corvid_runtime::TRACE_RUN_ID_ENV`, next to
`TRACE_SOURCE_ENV`). The binary records under that id when it is given, and
makes a fresh one otherwise, so the replay and differential tools, which
set only the path, are unchanged.

## Tested

`lineage_from_runs.rs` 3 passed (failed before: the listed id was not the
file's); `record_native` 4, `replay_native` 5, `replay_differential` 9, the
runtime's tracing tests 7. macOS, cargo 1.98.
