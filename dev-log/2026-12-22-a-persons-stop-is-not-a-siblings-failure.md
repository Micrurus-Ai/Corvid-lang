# A person's stop is not told as a sibling's failure

Readiness item 305 (#1197), found while fixing 303 (#1196).

**What was wrong.** When the person who started a run cancels it (`POST /runs/<run>/cancel` under `corvid serve`), the run's gate is set, and the run's code stops at its next model or tool call. The interpreter raised that stop as `InterpErrorKind::ParallelArmCancelled`, whose words are "parallel arm cancelled after a sibling failed (reversible boundary)", even for a run with no fan-out, where nothing failed. #1178 and #1196 kept those words out of the server's log and the person's record, but the error still carried them, and the run's trace kept them as the error the run ended with (`run_completed`), so a developer reading the trace looked for a failure that did not happen.

**What.**

- `corvid_runtime::parallel_group`: `StopCause` (`SiblingFailed`, `PersonStopped`), with `ArmGate::stop_cause` and `ArmGroup::stop_cause`. The rule for whether to stop is unchanged and still in one place: `is_cancelled` and `cancelled` are now `stop_cause().is_some()`. A run's gate (`run_root`) is set only by its person's cancel, and any other gate only by a failure in its group, so the gate that stops says why.
- `corvid-vm`: `InterpErrorKind::StoppedByPerson`, whose words are `corvid_runtime::activity::PERSON_STOPPED`, "the person who started the run stopped it", the same sentence as the person's record. It is not an outage, so no `try` takes it. `InterpErrorKind::stopped(cause)` picks the kind, and `is_stop()` is the one test for "a stop, not a failure" that the scheduler (`outcome_of`), the `parallel:` block and the fan-out use to skip a cancelled arm.
- Every place a stop is raised asks the gate why: before a model call (`prompt/cost.rs`), before a tool call (`interp.rs`), an arm that never started, and a group that came back cancelled (`parallel_arms.rs`). Replay stops a recorded-cancelled arm with no live cause, which stays a sibling's failure, as it was recorded.

**Decisions.**

- *The name.* `StoppedByPerson` says who, as the record's `Execution::stopped_by_person` does. `RunCancelled` was considered and rejected: a branch whose sibling failed is also "cancelled", which is the confusion this removes.
- *The words.* Reusing `PERSON_STOPPED` keeps one sentence for this stop wherever it is read.
- *`ParallelArmCancelled` stays* for a real sibling failure, with its words. It never reaches the top of a run on its own: the group returns the sibling's own error.

**Native code.** A built program has no person's cancel to carry. Only the interpreter gives a run a gate of its own (`Interpreter::new` takes `RunProgress::run_gate`), and only `corvid serve` gives a run its progress (`with_run_progress` in `serve_cmd/actions.rs`). A built server gives no run receipts yet (`run_receipts_not_built`), so nothing can cancel a run there. Native arms ask the same `ArmGate`, so when built servers gain runs, `stop_cause` is the one place they learn why; `before_tool_call` in `ffi_bridge/arm_scheduler.rs` today says "a parallel arm beside this one failed", which is the only cause a built program can have.

**Tests.**

- `corvid-vm` `live_progress::a_run_its_person_cancelled_says_the_person_stopped_it` (new): a run cancelled before its one tool call stops with `StoppedByPerson`, says the person's words and not "sibling", is not an outage, never calls the tool, and its trace's `run_completed` error says the same.
- `corvid-vm` `live_progress::a_fan_out_its_person_cancelled_says_the_person_stopped_it` (new): a fan-out cancelled while one item is held: that item finishes, the other two are cancelled and not failed, and the run stops with `StoppedByPerson`.
- `corvid-vm` `live_progress::a_siblings_failure_still_says_a_sibling_failed` (new): a failing item still cancels the others, the run fails with the item's own error, and `ParallelArmCancelled` keeps its words.
- `corvid-runtime` `parallel_group::a_persons_stop_is_not_a_siblings_failure` (new): the gate's cause for a run, a branch of it, and an arm inside a failed one.
- `serve_action_runs.rs::a_run_the_person_cancelled_is_traced_as_stopped_by_its_person` (new): under a real `corvid serve` that keeps traces, a cancelled run's trace ends with the person's words and no "sibling".
- Before the fix, the two `corvid-vm` cancel tests and the serve test failed: the kind was `ParallelArmCancelled` and the trace said "parallel arm cancelled after a sibling failed (reversible boundary)". The sibling test passed before and after, as it guards what must not change.
