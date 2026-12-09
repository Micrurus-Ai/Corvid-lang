### A scheduled job runs on the worker an enqueued job does

**What was wrong.** `corvid schedule run` built its own executor and a bare runtime, apart from `corvid jobs run`. A job fired by a schedule therefore had:

- no durable journal, so a retry repeated every paid model and tool call, and a `with batch` prompt was refused as outside a durable job;
- no model wiring, so a project answering from recorded answers (or a routed model) had no model at all;
- no `[io]` or `[http]` policy from the project, a consequential policy silently replaced by the runtime's default;
- no action path, so a schedule naming an action ran it as a plain agent.

Found by the Mac session on 2026-12-08 while proposing native durable jobs, and reported to this session, which owns the file.

**Fix.** One function, `commands::jobs::job_worker`, builds the pool's executor for both commands: the project's policies and model wiring on the runtime, the durable queue on the executor, and the action path around it. The copy in `schedule.rs` is gone.

**Why one function and not a second corrected copy.** This is the fault the repository's single-source rule names: two builders of "the same" worker drifted, and one enforced what the other never promised. Native durable jobs (`[jobs] run = "native"`) will change this one place.

**Three tiers.** Backend: a nightly schedule is a durable job. AI: its model calls are journaled and replayed on retry, under the project's budget and policies. Frontend: none.

**Proof.** `a_scheduled_job_has_the_projects_model_wiring`: the starter project, with a schedule added, answers its prompt from recorded answers when fired, with no key. The three existing schedule tests pass. Not shown: the test failing on the code before the fix (it was written after), and the journal and the policies, which the shared function gives by construction and `corvid jobs run`'s own tests cover.
