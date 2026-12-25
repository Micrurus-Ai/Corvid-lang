# A built server cancels a run

Slice 3 of [run receipts on a built server](../docs/proposals/run-receipts-on-a-built-server.md). `POST /runs/<run>/cancel` on a built server now stops the run as `corvid serve` does. The run stops at its next tool or model call, ends `cancelled` with status `499` and the cancelled result, and the person's record says they stopped it. Before, the built server refused the cancel with `501 run_receipts_not_built`, so a page's Cancel button did nothing after `corvid build`.

## How

- **The cancel line.** For a call that asks for a receipt, the server sends the body's length (`body_length`) on the call's first line. The runner then reads the body by that length and goes on reading lines, and `cancel` (`run_receipts::CANCEL_LINE`) asks the run's `RunProgress` to stop. The server holds the runner's input open only when it sent the length (`runs::Canceller`), so no runner waits on an open pipe for the rest of a body. A call whose body streams gets no length. Cancelling its run is refused by name, never answered as cancelled when it was not. Actions never stream a body today.
- **The run's gate is the program's gate.** `follow` makes the run's gate the gate of the program's own code (`arm_scheduler::set_run_gate`), as the interpreter's run starts inside it. Every tool and model call asks it, and a parallel group the run starts runs inside it.
- **Native model calls ask the gate.** They asked none before, not even inside an arm whose sibling failed, where the interpreter makes no further model call. `before_model_call` is asked at the start of `corvid_prompt_call_typed` and `corvid_prompt_stream_open`, which every native model call goes through.
- **Stopping outside an arm.** An arm unwinds by a held cancellation. The run's own code does not check for one, so it went on and answered success with an empty value. Outside an arm, a refused call now stops the program there, as any failure outside a `try` does (`stop_call`).
- **The answer.** `answer_stop`, which every stop goes through, answers a run whose person asked to cancel with the cancelled result and status `499`, and records `Execution::stopped_by_person`. That is `corvid serve`'s rule: a run asked to stop that did not finish first ended cancelled. The server settles its run by the same rule, with the status and result baked from `corvid_runtime::run_receipts`.

## Alternatives considered

- **A signal to the runner.** No portable signal exists on Windows, which the built server supports.
- **A file or socket the runner watches.** It needs polling or a platform-specific pipe. The runner's input is already a pipe from the server, open on every platform.
- **Framing every body.** Only a call with a receipt needs its input past the body, so only it is told the length. No other call's reading changes.

## Found and strengthened

- Native model calls ignored a cancelled arm's gate (above). A unit test now holds it: `a_failure_stops_an_arm_at_its_next_model_call`.

## Tested

- `cargo test -p corvid-cli --test a_run_is_cancelled_alike_on_both_servers`: one program on both servers. Compared: the cancel's answer (`202` and the running status), the final status read (`cancelled`, `499`, the cancelled result), that the call after the cancel is never sent, a second cancel (`200` with the final status), another person's cancel (`404`), and the person's record at `/__activity`. Before the change the built server answered `501`, made the second call and recorded success.
- `cargo test -p corvid-runtime --lib parallel_run`: 11 passed, the new test among them.
- `cargo test -p corvid-runtime --lib`: 1065 passed. `cargo test -p corvid-cli` for both earlier receipt tests, `serve_action_runs` (11) and `native_routes` (29): passed. `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-driver --lib`: one failure, `a_lambda_bound_without_a_type_is_refused_saying_what_to_write`, which fails on `main` until #1358 lands.

## Not tested

- The log line is not compared. The built server logs the runner's stop line, which says the person stopped the run in the interpreter's words; `corvid serve` logs its own line.
- A cancel that arrives while the server is still writing the body is written once the body is, by `Canceller::hold`. No test sends a body large enough to reach that.
