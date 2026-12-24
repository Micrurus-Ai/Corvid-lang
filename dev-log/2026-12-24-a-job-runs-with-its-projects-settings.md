# A job runs with its project's settings

[Proposal](../docs/proposals/a-job-runs-with-its-projects-settings.md). Readiness item 347, found with #1244.

## What it is

The worker of `corvid jobs run` and `corvid schedule run` built its runtime by hand, with the file root and HTTP allowlist only. A job's MCP call was refused as "not configured", a `requires:` prompt saw no catalog model, and a configured embedder or price was ignored. It now reads `corvid.toml` through `corvid_driver::apply_project_config`, the one step `corvid run` and `corvid serve` use, and refuses to start when the model catalog cannot be read, as `corvid run` does.

## Decisions

- **A job's approvals are refused.** A job has no person waiting: no terminal of its own and, for a job from `corvid jobs enqueue` or a `schedule`, no requester to queue for. The worker's approver is `ProgrammaticApprover::always_no()`. An untrusted MCP call answers the sentence that names the server and `trust = "autonomous"`; an `approve` is denied. Before, an `approve` in a job asked the worker's terminal.
- **`corvid serve`'s durable runs were already right.** They run on serve's runtime, built with the shared step, as the person who started the run, with that request's approver. Unchanged.
- **The native job runner** reads the `corvid.toml` carried beside it and denies on its closed standard input. That matches, except that it honours an inherited `CORVID_APPROVE_AUTO=1` and prints an approval card first. These are filed for the native side and not changed here.
- **The other runtimes built by hand** are listed in the proposal with why each stays: replays answer from their trace, the trace-diff reviewers run Corvid's own programs, and re-keying calls nothing outside.

## Found

- `docs/reference/stdlib/mcp.md` still said an untrusted call in an `@approval` action needed an `approve` of its own. That stopped being true when an untrusted call became an approval step. The page now says what is true and covers jobs.
- New finding: the replay commands (`corvid jobs replay`, `corvid replay`, `corvid test --from-traces` promotion, trace-diff impact) each carry their own model wiring from `ANTHROPIC_API_KEY` and `OPENAI_API_KEY`, a second copy of `apply_model_wiring` that lacks the other providers and recorded answers.
- New finding: the worker's human interactor is still the default, `StdinHumanInteractor`, so a job that asks a person for input reads the worker's terminal.

## Tested

See the pull request.
