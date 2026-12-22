# Built servers answer a retried call once

A program that declares `retries answered for:` now builds as a server. A call to `POST /actions/<name>` with an `Idempotency-Key` runs once. A retry from the same person, with the same key and input, gets the kept answer with `Idempotent-Replayed: true`, as under `corvid serve`. The same key with another input is refused `422 idempotency_key_reused`, a retry while the first call runs `409 retry_in_progress`, and a key on an action that needs no sign-in, or a key that is not 1 to 255 visible characters, `400`.

The answers are kept in `answered_calls.sqlite` in the data directory, the file `corvid serve` uses, so they survive a restart. A kept answer never holds a cookie or a credential.

For now, a built server told to keep nothing (`CORVID_SERVE_STATE=memory`) answers a keyed call `500 store_failed`, since each call runs in a process of its own. Give it a data directory.
