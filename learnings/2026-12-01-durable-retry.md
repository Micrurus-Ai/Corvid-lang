# 2026-12-01: `@retry` retries a durable action run

An action that runs as a durable job follows its `@retry(max_attempts: 3, backoff: exponential 250)`. A run that does not finish, because a provider is down or a runtime error occurs, is tried again after the backoff, up to three attempts in all. Calls an earlier attempt already made are not paid for again. An action that answers with its declared error result is not retried.
