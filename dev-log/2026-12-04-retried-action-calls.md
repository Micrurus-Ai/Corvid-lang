# 2026-12-04: A retried action call answers once (RA-1)

**What shipped.** Proposed in #231 on 2026-12-03 and built after a working day without objection.
- **The declaration.** A server declares `retries answered for: 24 hours`, from 1 minute to 720 hours (`E0733`).
- **The key.** A caller sends `Idempotency-Key` with `POST /actions/<name>`. The first call runs and its whole answer is kept, by person, action and key. A retry with the same key and the same request gets that answer, marked `Idempotent-Replayed: true`, and the action does not run again. That holds after a restart, too.
- **Refusals:**
  - the same key with another input is `422 idempotency_key_reused`;
  - a retry while the first still runs is `409 retry_in_progress`;
  - a key to a server that keeps no answers, or to an action that needs no sign-in, is `400`.
- **The contract** lists `retries: {header, kept_seconds}`, so a client sends a key only when the server honors it.

**Decisions made while building.**
- **No key without a sign-in.** An action that needs no sign-in refuses a key, because its callers cannot be told apart, so one caller's key could be answered with another's kept answer. A run start on such an action is refused for the same reason.
- **The whole answer is kept,** status, headers (never `Set-Cookie`) and body. So a retried durable run start returns the same run receipt with no code of its own.
- **The input is the request's bytes and media type.** The proposal said the same input; exact bytes is the strict reading, and a retry resends what it sent.
- **A call that never finished frees its key after ten minutes,** so a server stopped mid-call does not hold a key for the whole declared time.
- **Kept in `answered_calls.sqlite`** beside the activity history, or in memory without a data directory, and swept of old answers at start.

**Three tiers.** A page retries safely after a dropped connection; an assistant retries a timed-out tool call without doing it twice; the contract tells both whether the server honors keys. RA-2 is next: the TypeScript client (frontend development) and `corvid act --server` send a key.

**Tests:**
- `a_retried_call_answers_once_and_misuse_is_refused` and `a_key_to_a_server_that_keeps_no_answers_is_refused`, against a real `corvid serve`;
- the store's own tests;
- the range test;
- grammar drift evidence.
