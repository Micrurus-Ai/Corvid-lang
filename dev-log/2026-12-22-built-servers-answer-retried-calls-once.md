# Built servers answer a retried call once

One of the open parts of [native callers](../docs/proposals/native-callers.md), built as [built servers answer retried calls once](../docs/proposals/built-servers-answer-retries-once.md).

**What was missing.** `corvid build --target server` refused every program that declares `retries answered for:`. A program that wanted a lost connection's retry answered once could run only under `corvid serve`.

**What.**

- The store of kept answers moved from serve to `corvid_runtime::answered_calls` (a pure move, agreed with the serve side), with the key's check and the input's hash. Both servers call it.
- `arrive` is one immediate transaction. A built server runs each call in its own process, so two runners could have both seen a key as new. `calls_from_separate_connections_with_one_key_run_once` (8 threads, 40 rounds, a connection each) failed before with "8 callers ran the action" and passes after.
- A kept answer holds no header that carries a secret (`keeps_header`: `Set-Cookie`, `Cookie`, `Authorization`, `Proxy-Authorization`), held by `no_header_that_carries_a_secret_is_kept`.
- One decision for both servers: `AnsweredCalls::admit` checks the caller, the key and the input and says first, replay or which refusal, in the words serve has always answered (`RetryRefusal`). Serve's `answered_once` now calls it. Serve's answers do not change: `serve_retried_calls` passes unchanged.
- The runner (`ffi_bridge/retried_call_exports.rs`) admits a keyed call after its caller is checked and its input decoded, as serve does. A replay is answered through the answer envelope, which gains `headers` and a `kept` body. A first call is named to the server on a line of its own. The server keeps the answer it composed through a short run of the runner (`CORVID_KEEP_ANSWER`), before it answers, so a retry that follows finds it. That run leaves out the headers the server writes about the delivery (`x-corvid-request-id`, `connection`, `content-length`, `date`).
- The server hands the runner the key's bytes as text, a byte that is not text standing as U+FFFD, so a key that is not visible ASCII is refused by the one check.
- The build no longer refuses `retries answered for:`.

**Decided.** A built server checks `Prefer: respond-async` (`501 run_receipts_not_built`) before it claims a key, so a refusal for something not built is never kept as the call's answer.

**Found and filed.** Readiness 284: a built server told to keep nothing (`CORVID_SERVE_STATE=memory`) has nowhere to keep answers across its runners, and answers a keyed call `500 store_failed` naming the data directory, where `corvid serve` keeps them in memory.

**Tested.**

- `a_retried_call_is_answered_once_on_both_servers`:
  - The same seven calls go to each server: the first call, its retry, the key reused for another input, another person's call with the same key, a key on an action that needs no sign-in, a key that is not one, and an unkeyed call. Status, replay mark, media type and body are equal.
  - Each server ran each action as often as the other.
  - A restarted built server answers the retry from what it kept.
  - Neither store holds a session token or the CSRF cookie.
  - Six calls with one key sent at once to a built server run the action once; each is answered the result or `409 retry_in_progress`.
- `serve_retried_calls` (2), the `answered_calls` unit tests (4), `native_routes`' refusal test.
- Not tested: a grant's keyed call on a built server (the admission path is the same `caller`), and Windows, which CI runs.

**Added after streamed actions landed (#1175).** A keyed call to an action that answers a stream would have been admitted and never kept, so a retry got `409`. It is now refused before the action runs: `400 retry_key_on_a_stream`, in words kept once in `answered_calls::RETRY_KEY_ON_A_STREAM`, as agreed with the serve side. Readiness 288 is the built half; serve's half is 295. The retried-call test checks that the refused call neither runs nor is recorded, and that without a key the stream is sent. The test was not run against the code before the refusal; without it the call would have been answered `200` with a stream.
