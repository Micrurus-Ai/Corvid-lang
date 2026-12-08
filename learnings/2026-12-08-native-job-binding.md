# 2026-12-08: a compiled binary runs inside a durable job

A native binary built with `corvid build` joins a durable job when it is started with the job's queue and id:

```sh
CORVID_JOB_QUEUE=jobs.sqlite CORVID_JOB_ID=job-42 CORVID_JOB_OUTCOME=outcome.json ./target/overnight
```

Every model and tool call it makes is journaled in the job's rows. A later run of the same job is served those answers and makes no paid call again, whether that run is native or the interpreter's.

A `with batch` prompt now works natively inside a job. The run that submits the batch exits with status 75 and writes when to look again:

```json
{"outcome": "wait", "until_ms": 1765200000000, "reason": "the provider's batch `batch_abc` for the prompt `classify` is running"}
```

Each later run checks the same batch, and the run that finds the answer carries on.

Setting only one of `CORVID_JOB_QUEUE` and `CORVID_JOB_ID` stops the binary before it runs.

Not yet: `corvid jobs` does not launch compiled binaries, and the binary runs `main` rather than a named task with typed arguments. Both are planned in [native durable jobs](../docs/proposals/native-durable-jobs.md).

A job's arguments are now read the way `T.from_json_strict` reads them. A record argument carrying a key its type does not declare is refused (`PayloadType`, naming the key) instead of having the key dropped.
