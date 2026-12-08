# 2026-12-09: a compiled job runner

`corvid build --target=jobs` compiles a program into one binary that runs any of its agents as a durable job:

```sh
corvid build src/main.cor --target=jobs
CORVID_JOB_QUEUE=jobs.sqlite CORVID_JOB_ID=job-42 CORVID_JOB_OUTCOME=outcome.json target/bin/main-jobs
```

The runner reads the job's task and JSON arguments from the queue and decodes them by the agent's parameter types, records and lists included. It runs the agent with every model and tool call journaled in the job, prints the result as public JSON, and records the outcome:

```json
{"outcome": "success", "output_kind": "object", "output_fingerprint": "sha256:..."}
```

A payload the interpreter's worker would refuse is refused with the same kind and message, such as `PayloadType: agent `sort` param `urgent`: expected Bool, found a string`. A task the program does not declare is skipped.

Not yet: `corvid jobs` and `corvid serve` still run jobs on the interpreter. Choosing native jobs with `[jobs] run = "native"` comes next.
