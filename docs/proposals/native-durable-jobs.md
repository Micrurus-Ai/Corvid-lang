# Native durable jobs

**Status:** proposed 2026-12-08 by the Mac session. No grammar change. Filed on the roadmap by batch requests BR-5 ("Native durable jobs").

## The problem

A durable job runs only on the interpreter. `corvid jobs` and `corvid serve` lease a job and run its agent through `DefaultJobRuntimeExecutor`, which calls the interpreter with a runtime bound to the job (`Runtime::with_durable_job`). A native build never runs inside a job. So:
- a native `with batch` prompt always meets "batch prompts run inside a durable job";
- a native program cannot wait hours for a batch, retry from its journal, or resume after a crash;
- the work that most needs native speed, long overnight jobs over many records, is exactly the work that cannot have it.

What makes a job durable already lives in the runtime, not the interpreter:
- the journal that serves a re-run every model and tool call it already made (BR-1);
- the batch intent and its poll (BR-3);
- `RuntimeError::JobWaiting`, which the executor turns into `JobOutcome::Wait` (BR-2).

A native run reaches the same runtime through the runtime archive. So the missing pieces are narrow:
- binding a native run to its job;
- reporting "waiting" back to the worker;
- a way for the worker to start the job's agent natively.

## The design, in a realistic program

```corvid
prompt classify(ticket: Ticket) -> Category:
    with batch
    "Classify this support ticket: {ticket.text}"

agent overnight(tickets: List<Ticket>) -> Int:
    sorted = 0
    for ticket in tickets:
        category = classify(ticket)
        Ticket.save(Ticket { category: Some(category), ..ticket })
        sorted = sorted + 1
    return sorted
```

`corvid jobs run --native` (and `corvid serve`, for a program it built natively) runs `overnight` as compiled code. Each `classify` goes to the provider's batch API and the job waits with its worker freed. When the answer arrives, the compiled program runs again from the start, served from the same journal, and continues. The source is unchanged.

- **One job, one process.** The worker starts the program's compiled job runner for each leased job, as the native server starts its handler for each request. A job that crashes takes only its own process, and the worker records the failure and retries. Jobs run as concurrently as the pool allows; an in-process library would run them one at a time behind its lock (LF-0).
- **The job runner.** `corvid build --target=jobs` compiles the program into one binary that runs any agent a job may name. It reads the task name and its JSON arguments, decodes the arguments by the agent's parameter types through the typed-JSON plan the catalog already uses, and writes the result as JSON. An action's body is never run this way, as on the interpreter: actions keep their own path, which checks input and `requires`.
- **Bound to its job.** The worker passes the queue's location and the job's id to the runner (`CORVID_JOB_QUEUE`, `CORVID_JOB_ID`). The runner's runtime binds itself with the same `with_durable_job`, so its journal is the same rows in the same queue database. A job may start on the interpreter and resume natively, or the reverse, and still repeat nothing.
- **Waiting is an outcome, not a failure.** When the runtime raises `JobWaiting`, the runner exits with a distinct status and writes `{"wait_until_ms", "reason"}`. The worker maps that to `JobOutcome::Wait`, exactly as `DefaultJobRuntimeExecutor` maps the interpreter's error. Any other failure is the job's failure, with the runtime's message.
- **Native is chosen in source.** A project opts into native jobs with `[jobs] run = "native"` in `corvid.toml`, declared once. A program that cannot compile natively is refused when the worker starts, naming the reason `native_ability` gives, rather than running on the interpreter instead. Leaving the setting out keeps jobs on the interpreter, the tier that runs every program, as before. (Amended 2026-12-09 by ND-3. This was first written as a required declaration. It is not a consequential policy under "No hidden defaults": both tiers give every job the same outcome, refusals and fingerprint, ND-2's parity test shows it, and nothing about security, privacy, tenancy, cost or access changes with the tier. `[run] target` chooses `corvid run`'s tier the same way. Requiring it would break every existing project's worker for no safety gained. A value that names no tier is refused.)

## Alternatives considered

- **Load the program as a compiled library in the worker and call agents by name.** This avoids a process per job. But a library serves one call at a time, and a crash in one job would take the worker down. The job's isolation is part of what makes it durable.
- **Run each job's agent through the ordinary native binary entry.** A binary has one entry agent and command-line arguments, not JSON values of record types. The runner's name-and-JSON entry is what a queue holds.
- **Keep jobs on the interpreter and compile only their prompts.** This keeps two execution models inside one job and gains nothing a full native run does not.

## Across the tiers

- **Backend:** long durable work, the overnight job over thousands of records, runs at native speed with the same journal, waits and resumption.
- **Frontend:** unchanged. The receipt and status a page reads (`queued`, `running`, `waiting on the provider`, `succeeded`, `failed`) come from the queue, whichever tier ran the job.
- **AI:** an action an assistant enqueues runs through the action path, as today. When that path's agent runs natively, the assistant sees the same status and the same recorded steps.

## Slices

- [x] ND-1. The runtime binds a native run to a durable job from `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`, and reports `JobWaiting` through a distinct exit status and a wait record. Done 2026-12-09. The record is the worker's own `JobOutcome` as JSON tagged by `"outcome"`, written to the file `CORVID_JOB_OUTCOME` names; a wait exits 75. Tests (`crates/corvid-driver/tests/native_durable_jobs.rs`):
  - a native run bound to a job serves a journal the interpreter wrote;
  - the interpreter serves one a native run wrote;
  - a batch prompt waits and reports its wait.
- [x] ND-2. `corvid build --target=jobs`: the runner that takes a task name and JSON arguments, decodes them through the typed-JSON plan, and refuses an action's body. Tests: parity with `DefaultJobRuntimeExecutor` on every payload refusal (shape, arity, type) and on a successful run's output fingerprint. Done 2026-12-09, with these refinements:
  - *The runner reads its job, not its command line.* Bound by `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`, it reads the task and the payload from the queue row. Nothing is copied into arguments or the environment, where a large payload would not fit.
  - *The runtime makes the refusals; the compiler writes the table.* `main` hands the runtime a table of the program's agents, taken before codegen lifts anything into agents of its own: the runnable ones by position, the actions' bodies, and those native code cannot run, with why. `corvid_job_select` makes every refusal through `corvid_runtime::job_arguments`, the same functions the interpreter's executor now calls, and answers with the agent's position. Each argument is decoded by its parameter's plan, strictly (`corvid_job_argument`), and the result is recorded by its declared type's plan (`corvid_job_succeeded`).
  - *The outcome is a `JobOutcome` record.* It uses the same file as ND-1's wait. A refusal exits 1, a skip or success 0, a wait 75. An agent that fails while it runs exits non-zero with no record, and the worker records that as the job's failure (ND-3).
  - *An agent native code cannot run is refused by name* (`NativeUnsupported`, naming the type). The rest of the program still builds.
- [x] ND-3. The worker's native executor and `[jobs] run`, with the refusal when the program cannot compile natively. Done 2026-12-09 for `corvid jobs run` and `corvid schedule run`, which build their worker from one function (`job_worker`, from #368).
  - It builds the runner when it starts and runs every job that names no action in its own process. Actions keep their path on the interpreter.
  - A run that ends without an outcome record is the job's failure (`AgentNative`), with the end of its standard error.
  - Tests in `crates/corvid-cli/tests/native_jobs.rs`:
    - a job enqueued, waiting on a batch and resumed natively, answered from the journal, with the provider asked once;
    - a crash in one job's process recorded as that job's failure while the worker keeps running;
    - an unknown tier refused;
    - no setting runs on the interpreter.
- [ ] Widen native jobs, filed by ND-3:
  - `corvid serve`'s durable runs still use the interpreter;
  - `corvid jobs run` takes no `--with-tools-lib`, so a program that calls its own tools cannot choose native jobs;
  - a program with an action taking a `Caller` cannot compile natively at all, though the runner never runs an action's body.

## Not in scope

- Running an action's body natively. That follows the action path, which checks a caller and `requires` (B10-4b), and waits on native action support.
- WebAssembly jobs.
