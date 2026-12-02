# 2026-12-01: `corvid jobs enqueue` follows `@retry`

`corvid jobs enqueue --task nightly --source app.cor` now gives the job the retries its agent declares with `@retry(max_attempts: N)`. `--max-retries` still overrides it. A job enqueued without either is not retried: the old default of three retries is gone, because repeating paid work is the author's choice.
