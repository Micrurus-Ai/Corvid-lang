# 2026-12-03: `corvid act --server` starts a durable action as a run and follows it

**What changed.** A durable action, one that can reach a `with batch` prompt, is only ever started as a run, so `corvid act --server` used to stop at `409 respond_async_required`. Now:
- It reads the contract's `durable` mark for the action and sends `Prefer: respond-async` up front. The protocol says never to retry the POST.
- It prints the run's id and where to read it.
- It reads `GET /runs/<run>` with the grant and shows each change on stderr: the state, why the run waits, and each fan-out's finished count.
- When the run ends, it prints the result as a synchronous call would and exits 1 if the run failed or was cancelled.
- Reads come every second while the run works and every ten seconds while it waits in the queue or on a batch. Five failed reads in a row stop the command, which says the run keeps going on the server.

**One rule for "durable".** `ApplicationContract::durable_action_names` is now the one rule `corvid serve` and `corvid act` read. `serve` used to filter the contract's actions inline.

**Fixed on the way:** `ended_state`'s comment still said serve could not cancel a whole run, which CR-1 changed.

**Tests:**
- `corvid_act_starts_a_durable_run_and_prints_its_result`, against a real `corvid serve` with the stand-in batch provider. The command starts the run with a grant, shows it waiting, and prints `"shipping"` when the batch answers.
- Unit tests for the progress line and the result's exit status.
