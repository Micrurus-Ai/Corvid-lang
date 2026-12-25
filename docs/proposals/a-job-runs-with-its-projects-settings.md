# A job runs with its project's settings

Readiness item 347. Status: built.

## The problem

`corvid jobs run` and `corvid schedule run` run each job on a runtime their worker (`commands/jobs.rs::job_worker`) built by hand. It set the file root and the HTTP allowlist from `corvid.toml`, and nothing else: no MCP servers, no embedder, no model catalog. So the same code behaved differently as a job:

- a call to an MCP tool was refused as "MCP server `x` is not configured", with the entry in `corvid.toml`;
- a prompt that chooses its model with `requires:` could not see the models `[llm.models.*]` declares, and a configured price did not price a job's calls;
- `[rag] embedder` was ignored, so a job's search fell back to lexical search.

`corvid run`, `act`, `test`, `eval` and `corvid serve` read those settings through one step, `corvid_driver::apply_project_config` (#1244). The worker was left out because its runtime had no approver of its own: it got the default, the terminal, and an untrusted MCP call needs an approver.

## The decision: a job's approvals are refused

A job has no person waiting on it. The worker is a background process: its terminal, if it has one, belongs to whoever started it, not to whoever the job is for. A job enqueued with `corvid jobs enqueue` or fired by a `schedule` carries no requester, so there is no one to put in the app's approval queue either.

So the worker's runtime refuses every approval a job reaches, and never asks a terminal:

- A call to an MCP server declared without `trust = "autonomous"` answers the `Err` value the program already handles: "approval denied for MCP call `explain` on untrusted server `reviewed` (mark it trust = "autonomous" in corvid.toml to skip approval)". It is the sentence an action with no `@approval` gets under `corvid serve`.
- An `approve` statement in a job is denied, as it is in a served action with no `@approval`.

To let a job call the server, the project declares it: `trust = "autonomous"` under `[mcp.servers.<name>]`. Work that needs a person's yes is an action behind `@approval(...)`, called by that person, from a page, a client or an assistant.

### Alternatives considered

- **The terminal, as before.** A worker started in a shell would stop each job's run until someone typed `y`, its lease would run out meanwhile, and a worker with no terminal would deny anyway. Whether a call is allowed would depend on how the worker was started, which is a hidden default.
- **The app's approval queue.** Right when the job carries the person who started it, and that is what `corvid serve`'s durable runs do (below). A job from `corvid jobs enqueue` or a `schedule` names nobody; queuing a request no one made, for a role no source names, would be a decision the program never wrote. If jobs come to carry a requester, this is where they go.
- **Allow, because the operator started the worker.** Nothing is silently allowed: the source says which servers are trusted.

### Where else jobs run

- **`corvid serve`'s durable runs** (an action that can reach a `with batch` prompt, called with `Prefer: respond-async`) already run on serve's own runtime, built with `apply_project_config`, through the path every action call takes, as the person who started the run, with that request's approver. Nothing changes there.
- **A built program's job runner** (`[jobs] run = "native"`, Mac's side) reads `corvid.toml` carried beside it: the model catalog and the MCP servers. Its approver is the terminal, and the worker starts it with standard input closed, so a job's untrusted MCP call is denied with the same sentence. Two differences remained, filed for the native side as readiness item 316: the runner inherited `CORVID_APPROVE_AUTO=1` from the worker's environment, which approved everything, and it wrote an approval card to its output before it read the closed input. Since 2026-12-24 the runner refuses as the interpreter does: a run bound to a durable job decides every approval by `ProgrammaticApprover::always_no()`.

## The decision: a question to a person is refused where no one can answer

Readiness item 379, found with #1282. `ask(question, T)` and `choose(options)` wait for a person's answer. The runtime builder's default answerer is the terminal, and neither the worker nor `corvid serve` named another. So a job's `ask` printed the question to the worker's output and read the worker's standard input: a worker whose input was open waited there, with its lease running out, and one whose input held anything took that as the answer. `corvid serve` was the same for every request, durable or not: the request waited on the server's terminal, which belongs to whoever started the server.

An `ask` has no `Result` to answer with: it gives a `T`. So where no one can answer, it stops the run with a refusal of its own kind, `RuntimeError::NoPersonToAsk`, which names the question, why no one can answer it and what to do. It is a decision, not an outage, so a job's retries are not spent waiting for a different answer.

- **In a job** (`corvid jobs run`, `corvid schedule run`): "nobody can answer `ask("How many seats?", Int)`: a job has no person waiting on it. Give the job the answer as its input when it is enqueued". The job ends failed with that sentence as its failure. A `choose` names itself as `choose(one of 2)`.
- **In a request `corvid serve` answers, and in a durable run it started**: the server log carries the sentence "… a served request's caller is not at the server's terminal. Take the answer as the action's input, so the page or client asks for it". The caller gets `500` with the public code `no_person_to_ask` and a fixed sentence that leaves the question out, since its text can hold data: "this request asked a person a question, and a served request has no one at the server to answer it; the action should take the answer as its input". A durable run ends `failed` with that answer as its result.

The one answerer is `corvid_runtime::human::NoOneToAsk`, with a case for each place; the worker and serve each name theirs where they build their runtime.

### Alternatives considered

- **Read the terminal, as before.** It hangs a job or a request on a terminal no one watches, and what the answer is depends on how the process was started.
- **Hold the question for the caller, as an approval is held.** Right for a served request in time: the caller is a person at a page, and the page could show the question and send back the answer, as the approval queue does for a yes or no. It needs a held-question store, a page part and resumption from the question, which an `ask` mid-expression does not have today. Until then the refusal says to take the answer as the action's input, which the generated form already asks for. A job from `corvid jobs enqueue` or a `schedule` names no one to hold it for.
- **Answer with a default value.** A made-up answer is a hidden default the program never chose.

### Where else a question can be asked

- **A built program**, and so a built job runner (`[jobs] run = "native"`): native code does not compile `ask` or `choose` yet; `corvid build` refuses them by name, and a worker with `[jobs] run = "native"` refuses to start on such a program. When native `ask` is built, a run bound to a durable job answers with the same refusal, and a built server's request with the same public answer, with a test that runs the same program on both tiers.
- **`corvid run`**: a person runs it at a terminal, which still answers.
- **A replay**: answers each question from its trace.

Built since: an action, a route or a scheduled job that can reach an `ask` or a `choose` is refused when checked (`E0747`), by `corvid check`, `corvid serve` and `corvid build`; see [a served action cannot ask a terminal](a-served-action-cannot-ask-a-terminal.md). An agent queued by name is still refused only when the question is reached.

## Every runtime the CLI built by hand

| Where | What it runs | Now |
| --- | --- | --- |
| `commands/jobs.rs::job_worker` (`corvid jobs run`, `corvid schedule run`) | a program's jobs | `apply_project_config`, approvals refused, a question to a person refused |
| `serve_cmd.rs` | served requests and durable runs | already `apply_project_config` (#1244); a question to a person refused |
| `source_runtime.rs` (`corvid test`, `corvid eval`) | a program's checks | already `apply_project_policies` |
| `corvid_driver::interpreter_runtime` (`corvid run`, `corvid act`) | a program | already `apply_project_policies` |
| `commands/jobs.rs::cmd_jobs_replay`, `corvid_driver::replay`, `test_from_traces/promote.rs`, `trace_diff/impact.rs` | a replay of a recorded trace | unchanged: a replay answers each call from its trace and reaches no server. Each builds its own model adapters from `ANTHROPIC_API_KEY` and `OPENAI_API_KEY` for a differential replay, a second copy of the model wiring, filed as a new finding |
| `trace_diff/policy.rs`, `trace_diff/reviewer_invocation.rs` | Corvid's own reviewer programs, not the user's | unchanged: they read no project |
| `migrate_rekey_cmd.rs` | re-sealing `Secret` columns | unchanged: it calls no model, tool or server |

Browser tools stay out of the worker, as they stay out of serve: one browser per runtime would be shared by the worker's concurrent jobs.

## The three tiers

- **Backend.** A job is the same code as a request: it reaches what the project declares, and only that.
- **AI.** A job's model calls are priced and routed by the deployment's catalog, as a request's are; an outside tool is trusted only where `corvid.toml` says so.
- **Interface.** Nothing new: a person approves work by calling an action behind `@approval`, which the generated page and the approval queue already show.

## Tests

`crates/corvid-cli/tests/a_job_runs_with_its_projects_settings.rs`: a job's call to a trusted MCP server (`corvid mcp serve`) answers what `corvid run` answers; a job's call to an untrusted one answers the refusal sentence, with the worker's standard input held open so a worker that asked its terminal would hang; a job's `requires:` prompt is answered by the model the project's catalog declares.

`crates/corvid-cli/tests/a_job_that_asks_a_person_is_refused_by_name.rs`: a job's `ask` and `choose`, run by `corvid jobs run` with its standard input held open, end failed with the refusal sentence; a served request's `ask` and a durable run's answer `500 no_person_to_ask`, with serve's standard input held open.

## Out of scope

- Jobs that carry the person who enqueued them, so their approvals could wait in the queue.
- The native runner's two differences above.
