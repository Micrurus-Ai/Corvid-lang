### A compiled binary runs inside a durable job (native durable jobs ND-1)

**Why.** A native binary was never inside a durable job. Its `with batch` prompt always met the refusal outside a job, and it could not wait for a batch, run again from its journal, or resume after a crash. ND-1 is the first slice of [native durable jobs](../docs/proposals/native-durable-jobs.md). It binds a compiled run to a job and reports a wait. Running the job's agent with typed arguments is ND-2. The worker launching the binary is ND-3.

**What changed.**

- **Binding.** With `CORVID_JOB_QUEUE` and `CORVID_JOB_ID` set, the native runtime opens the queue with `DurableQueueRuntime::open` and binds itself with `Runtime::with_durable_job`. These are the queue rows and the binding the interpreter's worker uses. The journal is the runtime's own (`job_journal.rs`), so nothing is copied for native code.
- **Refusals.** Naming only one of the two variables, or a queue that cannot be opened, refuses to start rather than running unjournaled.
- **Waiting.** A `RuntimeError::JobWaiting` reaching the native error path (`outage::fail_error`) ends the run with exit status 75 (`EX_TEMPFAIL`). The run records the worker's own `JobOutcome::Wait`, as JSON tagged by `"outcome"`: `{"outcome": "wait", "until_ms", "reason"}`. The record goes to the file `CORVID_JOB_OUTCOME` names, or to standard error without one.
- **Embedded libraries.** An embedded library is never bound to a job. Its batch prompts still meet the refusal outside a job, so a library never exits its host.

**Design.**

- *An exit status, not an outage.* A wait is not a failure: `try` must not catch it, and the job must not use up an attempt. It is the same `JobOutcome::Wait` the interpreter's worker maps the error to. Status 75 is the conventional "try again later", distinct from the 1 every failure exits with.
- *The worker's own outcome type as the record.* `JobOutcome` gained a JSON form, so the worker (ND-3) reads back exactly the value the interpreter's executor returns, with no second copy of the format. ND-2's runner records success, failure and skip the same way.
- *A record file, with standard error as the fallback.* The worker reads a file it named. A person running the binary by hand still sees the wait.
- *Both variables or neither.* Half a binding could only run unjournaled, which would repeat paid calls. That is a consequential default, so it is refused.

**Three tiers.** Backend: one journal serves both tiers, so a job can move between the interpreter and native code without paying for a call twice. AI: a native batch prompt now waits for its batch, at batch prices. Frontend: nothing yet, because a run started from the UI goes through `corvid serve`'s interpreter worker until ND-3.

**Proof.** `crates/corvid-driver/tests/native_durable_jobs.rs` holds four tests:

- a native run is served the greeting the interpreter journaled, and asks no model;
- the interpreter is served the one a native run journaled;
- a native batch prompt waits with status 75 and a record a minute out. Its second run checks the same batch and waits again, reporting "0 of 1 answered" on standard error. The interpreter then finishes the job without submitting a second batch;
- half a binding refuses to start.

Proved by revert: without the binding, the first three fail.

**Found and strengthened.** The interpreter's job executor read a job's arguments with `conv::json_to_value`, a converter of its own, not the public JSON mapping that `T.from_json`, routes and compiled code use. It also fingerprinted results with `value_to_json`. A compiled runner would have accepted different payloads and fingerprinted results differently. Now `corvid_runtime::job_arguments` holds the schedule-envelope unwrapping, the shape, arity, type and action-body refusals, and the success fingerprint, for every executor. The interpreter decodes each argument through the public mapping, strictly, and encodes the result the same way. A payload with an unknown key in a record is now refused (`PayloadType`, naming the key) instead of silently dropping the key. Test: `an_argument_is_read_by_the_public_mapping_strictly`.
