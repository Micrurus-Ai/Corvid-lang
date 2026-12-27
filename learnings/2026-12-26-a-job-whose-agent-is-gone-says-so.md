# A job whose agent is gone says so

A durable job names the agent it runs. When the program has no agent or action by that name, because the job was added by hand or was stored before the agent was renamed or removed, the worker fails the job at once and says why:

```text
job job_1 failed and will not run again (AgentNotDeclared): the program declares no agent or action named `nightly`, so job `job_1` cannot run and is not tried again; restore `nightly` and requeue the job with `corvid jobs retry --job job_1`, or cancel it with `corvid jobs cancel --job job_1`
result: succeeded=0 failed=1 waiting=0 skipped=0 total=1
```

- The job is dead-lettered on its first attempt, whatever retries it has left: waiting cannot make the agent appear. `corvid jobs inspect` and `corvid jobs dlq` show the same kind and reason.
- After restoring the agent, `corvid jobs retry --job <id>` runs it again. Add `--state <path>` when the queue is not the default one.
- `corvid jobs run` and `corvid schedule run` print a line like the first one for every job they dead-letter, as it happens, including a job whose retries ran out.
- The interpreter and a compiled job runner (`[jobs] run = "native"`) give the job the same record and the same line.

- A failed job's reason never shows a secret: every value of an environment variable whose name ends in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD` is replaced with `<redacted>` before the worker stores or prints it, and `corvid jobs dlq` and `corvid jobs inspect` replace them in older records too.

The `result:` line counts `waiting=`, the runs released to wait for a provider's batch. `skipped=` is printed beside it with the same number for at least two releases and six months, and will then be removed: a script should read `waiting=`.

Before, such a job was counted as `skipped` and nothing else. It stayed leased until its lease ran out, and was then taken and skipped again for as long as the worker ran.
