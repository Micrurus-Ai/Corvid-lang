# A job that runs longer than its lease is run once

A worker claims a job for a fixed time, its lease: 60 seconds unless `--lease-ttl-ms` says otherwise. The worker renews the claim for as long as it works on the job, so a job may take longer than its lease, as one with a slow model call does, and is still run once.

```corvid
prompt summarize(text: String) -> String:
    "Summarize {text}"

agent digest(text: String) -> String:
    return summarize(text)
```

```sh
corvid jobs enqueue --state jobs.sqlite --task digest --payload '["the quarterly report"]'
corvid jobs run --state jobs.sqlite --source app.cor --workers 2 --lease-ttl-ms 2000
```

With a model that takes six seconds, the model is asked once and the job succeeds on its first attempt:

```text
result: succeeded=1 failed=0 waiting=0 skipped=0 total=1 lost=0
```

- This holds for `corvid jobs run` and `corvid schedule run`, on the interpreter and with `[jobs] run = "native"`, and for `corvid serve`'s durable runs. They share one renewal.
- The renewal runs on a thread of its own, so a worker busy with its jobs still renews.
- The lease is how long a job stays claimed after its worker stops. A worker that is killed renews no more, and another worker takes the job when the lease runs out. A shorter lease means a killed worker's jobs are picked up sooner.
- A worker can find its claim gone: it was stopped for longer than the lease and another worker took the job, or the job was cancelled or drained while it ran. It then stops that run and records nothing for the job. It prints why, the job gets a `lease_lost` audit event (`corvid jobs approval audit --job <id>`), and the run is counted in `lost=`.
- A call already on its way when the claim is lost, such as a tool call, still finishes. Its result is not recorded.
- A concurrency limit on a queue holds when several workers or processes lease at the same moment.
