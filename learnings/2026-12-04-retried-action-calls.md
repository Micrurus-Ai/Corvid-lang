# 2026-12-04: Retry an action call without running it twice

Declare how long answers are kept:

```corvid
server app:
    retries answered for: 24 hours
```

Then send an `Idempotency-Key` header with `POST /actions/<name>`, and the same key on a retry. The retry gets the first call's answer, marked `Idempotent-Replayed: true`, and the action runs once, even across a restart.

Misuse is refused:
- the same key with a different input is `422`;
- a retry while the first call is still running is `409`;
- a key on a server that declares nothing, or on an action that needs no sign-in, is `400`.
