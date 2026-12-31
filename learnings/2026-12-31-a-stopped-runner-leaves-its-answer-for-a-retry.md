# A late call's answer is kept for its retry on a built server

When a built server has to stop a call's runner itself, because the runner ran past the request's time limit and did not stop on its own, the late `504` its caller gets is now kept under the call's `Idempotency-Key`. A retry with the same key gets that `504` again, marked `idempotent-replayed: true`, as on `corvid serve`. Before, the retry was told `409 retry_in_progress` until the key counted as unfinished, ten minutes later.
