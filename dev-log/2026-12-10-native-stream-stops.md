### A built server's stream stops with serve's codes (native route handlers NR-4b)

**Why.** NR-4a streamed a route's items in a built server. It refused, at build, a stream route that could stop on a declared limit: an `@budget`, a prompt's token limit or confidence floor, or a `try ... timeout`. Native code stopped on those with only a message, so the server could only have answered `handler_failed`, where `corvid serve` answers `budget_exceeded`, `token_limit_exceeded`, `confidence_below_floor` or `handler_timeout`. Answering with the weaker code would have been degrading, so those routes were refused.

**What changed.**

- **One description of a declared stop.** `corvid_runtime::public_failure_text::TypedStop` holds each stop's status, code and sentence, and the timeout sentence moved beside it. `corvid_driver::public_failure` maps the interpreter's errors through `TypedStop` with the same words, so the two servers cannot word a stop differently.
- **The stop paths carry their stop.**
  - The held failure (`Held`) keeps its `typed` stop.
  - `fail_typed` and `fail_stop_typed` take one.
  - The budget stop (`stop_if_passed`) passes `Budget`, the stream limits (`NativeStream::stop`) pass `TokenLimit` or `ConfidenceFloor`, and a `RuntimeError::TimedOut` passes `Timeout`.
  - Every place the program ends on an uncaught failure goes through one `stop_program`. That includes the entry's `corvid_outage_stop_if_pending` and `corvid_library_failed`.
- **The runner answers before it stops.** While `corvid_route_streamed` reads a route's stream, `stop_program` first calls `answer_stop`. It writes `failed` with the stop's code and sentence, or `handler_failed` for any other failure, and the first terminal event wins. A failure held for a `try` that never took it is answered the same way.
- **The refusal is lifted** (`typed_stop` in `route_runner.rs` is gone).

**Design.** The kind of stop travels with the failure from the place it is known, so the budget's amount and the token limit reach the sentence. Mapping exit statuses was rejected in the NR-4 design because it loses them.

**Three tiers.** Backend: a stream route with an `@budget` runs natively and stops at the same item, with the same answer, as in development. Frontend: the client reads `budget_exceeded` from either server and can say why the answer stopped. AI: an assistant streaming from a deployed app learns the limit it hit, by code.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`, on the test mock model priced by the program. `corvid serve` and the built server give identical event sequences for four stops:
- an `@budget` streaming agent passing its budget on the second item;
- a `try ... timeout 50` around a slow call;
- a prompt over `max_tokens`;
- a prompt whose confidence falls below its floor.

Each ends with serve's code.
