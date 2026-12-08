### A compiled job runner (native durable jobs ND-2)

**Why.** ND-1 bound a compiled binary to a durable job, but a binary runs only `main`, with command-line arguments. A queue holds jobs that name any agent, with JSON arguments of record and list types. ND-2 is `corvid build --target=jobs`: one binary that runs whichever agent its job names, as the interpreter's worker does. ND-3 has the worker launch it.

**What changed.**

- **Codegen.** `ObjectEntry::JobRunner` gives the object a `main` that:
  - starts the runtime as the entry `main` does;
  - hands the runtime a table of the program's agents;
  - switches on the position the runtime answers;
  - decodes each argument through its parameter type's public JSON plan;
  - calls the agent as the entry `main` does, with the run traced, `@budget` scoped and an uncaught outage stopped;
  - records the result through its declared type's plan.

  The table is built from the program as checked, before codegen lifts match arms, routes and lambdas into agents. A job therefore sees exactly the agents the interpreter's executor sees.
- **Runtime.** `job_runner_exports.rs` adds three calls:
  - `corvid_job_select` reads the bound job's row and makes every refusal;
  - `corvid_job_argument` decodes an argument, or refuses it as `PayloadType`;
  - `corvid_job_succeeded` prints the result and records its fingerprint.

  The refusals and the fingerprint are `corvid_runtime::job_arguments`'s. ND-1 moved the interpreter's executor onto those same functions.
- **Driver and CLI.**
  - `build_job_runner_to_disk` writes `<stem>-jobs` beside the native binary, with the same `corvid.toml` and models.
  - The native ability refusal applies first.
  - `corvid build --target=jobs` calls it.
- **Refactors.** Two pure moves, in commits of their own: the runtime start-up (`emit_runtime_start`), and the traced agent call with its run-completed record (`emit_traced_agent_call`, `emit_trace_run_completed`). The entry `main` and the runner's `main` now share them.

**Design.**

- *The runner reads its job, not its command line.* The queue row is the one source of the task and the payload. Nothing is copied into arguments or the environment, where a large payload would not fit.
- *The compiler writes a table, and the runtime decides.* The refusals live in Rust beside the interpreter executor's, not in generated code, so there is one copy.
- *Unsupported agents are refused per agent.* An agent whose parameter or result has no native JSON form fails its job as `NativeUnsupported`, naming the type, while the rest of the program builds. Refusing the whole build would block every job over one helper agent nobody enqueues.
- *Agent failures leave no record.* A native failure ends the process from many places: outages, traps, budget stops. The worker reads "non-zero with no record" as the job's failure, with standard error as the message (ND-3). Writing a record from each of those places would be a second failure path to keep in step.

**Three tiers.** Backend: a job runs at native speed with the interpreter's exact refusals and fingerprint. The parity test shows each outcome is identical, field for field. AI: an agent an assistant's action enqueues will run natively once ND-3 lets a project choose it. Frontend: unchanged, because a page reads the job's status from the queue whichever tier ran it.

**Proof.** `crates/corvid-driver/tests/native_job_runner.rs` runs fourteen payloads through both the runner and `DefaultJobRuntimeExecutor` and asserts the outcomes are equal and of the expected kind:
- successes: a record with a `Bool` and a `Float`, a list, both options, no result, an `Int` where a `Float` is declared, and a schedule's envelope;
- `PayloadShape`;
- `PayloadArity`;
- three `PayloadType` cases: a wrong type, a wrong field, and an unknown key;
- a skip;
- `ActionNotRunAsAgent`.

A runner outside a job refuses to start. The codegen suite passes after the two refactors.
