# A stopped run records its end on both engines

A program that stopped, for example on a model reply its type refused, ended its trace differently on the two engines. The interpreter wrote `agent_finished` (not `ok`) for each agent still open, then `run_completed` (not `ok`) with the error. A built program wrote nothing after the last event before the stop, so a reader of its trace could not tell a stopped run from one still going. Five lines of `tests/both_engines/known_differences.txt` were this.

## What changed

**Native code.** Every stop of a built program ends in `ffi_bridge::outage::stop_program`. Before it answers and ends the process, it now ends the run's trace as the interpreter does: each compiled agent still open is ended as not `ok`, innermost first (`agent_frames::native_leave_all`), then the run as failed (`native_trace::run_stopped`). A run whose trace never started, or that already ended, is left as it is. The words recorded are the ones the program says it stopped with: the first line of the stop's message without the fixed opening it is written with (`error: `, `corvid: runtime error: ` or `corvid: `).

**The interpreter.** It recorded the error with its byte offsets first, `[141..149] unusable reply: ...`. A built program does not carry those offsets, and they move with every edit of the source, so they cannot be compared. Desktop and I chose to record the words alone, as the program says them (`InterpError::as_recorded`). The place is still printed, as a file, line and column, when the run stops. This covers a stream that stops too: both of its callers in `value/stream.rs` use `as_recorded`.

**Replay.** Replay compares the recorded error with the live one, in all three modes. A trace written by an earlier release has the offsets, so it would no longer replay: `docs/stability.md` promises it does. All three modes now compare through one function, `same_error`, which leaves out a leading `[a..b] ` on both sides. It uses the rule `browser_answers` already had for an answer's `detail`, lifted into `corvid_runtime::source_position::without_position` so there is one copy. Only two numbers joined by `..` count as a place: text that starts with other words in brackets is compared as it is.

## Alternatives

- Native code carries the offsets in its stop places, so both record them. Rejected: offsets mean nothing to a reader, change with every edit, and the run already prints a file and line.
- Leave old traces to diverge. Rejected: the stability promise.

## Found and strengthened

- `scripts/both_engines.py` on macOS: the work folder is reached through `/var`, a link to `/private/var`, and a program names the real path, so two lines of `no_answer.txt` never matched on a Mac. The folder is now resolved to its real path.

## Tested

On macOS:
- New `corvid-vm` tests in `tests/recorded_stops.rs`. One holds that a stopped run, and a stopped stream, is recorded with the words alone. The other turns a recorded trace into the old form and replays it against the program with every offset moved. It fails when `same_error` compares the text exactly.
- `scripts/both_engines.py`: the five programs now stop alike on both engines with the same trace, and moved from `known_differences.txt` to `no_answer.txt`. The whole check passes.
- New unit test for the words a native stop records.
- `corvid-runtime` library (1325), `corvid-vm` library (355), and the runtime's replay and record test files pass.
- Native and server test files that read a run's end pass: `record_native`, `replay_native`, `native_prompt_streams`, `secret_values`, `replay_orchestrator`, `native_connectors`, `tokens_and_passwords`, the time-limit file (15), `a_media_answer_or_a_redirect_ends_its_run_on_both_servers`, `serve_action_runs`, `untyped_json_builds_alike_on_both_engines`, `c2_trace_integration` and `demo_project_defaults`.

## Not tested

- Windows and Linux, which CI runs.
