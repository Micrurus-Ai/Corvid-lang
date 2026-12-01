# 2026-12-01: an action that can reach a `with batch` prompt runs as a durable job

An action whose calls can reach a `with batch` prompt is marked `durable` in the application contract. It is called only for a run receipt: a plain POST gets `409 respond_async_required`.

To serve such a program, set `CORVID_SERVE_DATA_DIR` and declare how long a finished run stays readable, once, in a `server` block: `runs kept: 168 hours`. The duration is the language's duration literal, so `7 days` is refused (`E0730`), because a day has no fixed length. The action must require a sign-in, because a durable run runs as the person who starts it.

Enqueuing the run and reading its status come next (DR-2).
