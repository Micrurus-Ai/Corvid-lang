### The worker runs jobs as compiled code (native durable jobs ND-3)

**Why.** ND-1 bound a compiled binary to a job and ND-2 compiled the job runner, but no worker launched it. ND-3 lets a project choose native jobs and has `corvid jobs run` run them.

**What changed.**

- **`[jobs] run`.** `"native"` or `"interpreter"` in `corvid.toml` (`JobsConfig::tier`). An unknown key or a value that names no tier refuses to start.
- **The native executor** (`corvid-cli/src/native_jobs.rs`) runs each leased job in its own process: the runner with `CORVID_JOB_QUEUE`, `CORVID_JOB_ID` and an outcome file it names. It reads back the `JobOutcome`. A run with no record fails as `AgentNative`, with the end of its standard error and its exit status or signal. A runner that cannot start fails as `NativeRunner`. The outcome file is named by a hash of the job id, so no id can name a path.
- **`job_worker`** (shared by `corvid jobs run` and `corvid schedule run`) builds the runner when the worker starts if the project chose native. A program native code cannot compile is refused there with the build's diagnostics and the way back (`run = "interpreter"`). `ActionJobExecutor::with_plain_jobs` sends every job that names no action to the runner; actions keep their path on the interpreter. The worker prints which tier it runs. The queue's own database path (`DurableQueueRuntime::database_path`) is what each job's process opens; a queue in memory is refused for native jobs.
- **Test stand-in.** `CORVID_TEST_MOCK_LLM_BATCH_STATE` keeps the env stand-in's checked batches in a directory, so a batch a job's first process checked is answered in its next. Each native job is its own process.

**Design.**

- *Native is opted into; leaving the setting out keeps the interpreter.* The proposal first said the tier must be declared. Under "No hidden defaults" that applies to a policy with a security, privacy, tenancy, cost or access consequence. The tier has none: ND-2's parity test shows both tiers give a job the same outcome, refusals and fingerprint. `[run] target` already chooses `corvid run`'s tier this way. Requiring it would break every existing project's worker for no safety gained. The proposal is amended with this reasoning.
- *Narrowed by refusing.* A program that cannot compile natively is refused at start, never run on the interpreter in its place.
- *A crash is one job's failure.* The process boundary is the isolation: a trap, a signal or an agent's failure ends one process, and the worker records it and leases the next job.

**Found and filed.**

- `corvid schedule run` built its executor apart from `corvid jobs run`: no durable queue, so a scheduled job was not journaled and a batch prompt was refused, and none of the action path, `[io]` and `[http]` policies or model wiring. The schedule runner is Desktop's, so it was filed and Desktop was told; Desktop fixed it in #368 with one `job_worker` for both commands. ND-3's tier choice lives there, so scheduled jobs follow `[jobs] run` too.
- Native jobs are not yet everywhere a worker runs: `corvid serve` still uses the interpreter. Also not yet covered: a tools library for `corvid jobs run`, and programs with a `Caller` action. Filed at the front of the section as the widening.

**Three tiers.** Backend: a project's overnight work runs as compiled code by changing one line, with the same journal, waits and outcomes. AI: an agent's batch prompts wait natively at batch prices. Frontend: the queue's status, which a page reads, is unchanged whichever tier ran the job.

**Proof.** `crates/corvid-cli/tests/native_jobs.rs`, through the `corvid` binary:
- a batch job waits with no attempt used, is checked again by a new process, and is answered natively from its journal, with the provider asked once;
- a job that divides by zero fails as `AgentNative` while the next job succeeds;
- an unknown tier is refused;
- no setting runs on the interpreter.
