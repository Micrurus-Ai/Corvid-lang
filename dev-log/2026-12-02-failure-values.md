# 2026-12-02: A `try` fallback sees which failure happened

**What shipped (failure values FV-1, [proposal](../docs/proposals/failure-values.md)).**
- **`else failure -> <fallback>`** names the outage the fallback answers. The plain `else <fallback>` is unchanged.
- **Built-in `Failure`** (`kind`, `call`, `message`) and **`FailureKind`** (`Tool`, `Model`, `Database`, `Timeout`, `Unusable`). A `match` on the kind must cover every kind or end with `_`.
- **The kind comes from the one outage rule.** `RuntimeError::outage_kind` and `InterpErrorKind::outage_kind` return it, and `is_outage` is now "has a kind", so the two cannot disagree. The list lives in `corvid-trace-schema`, beside the trace that records it.
- **`call`** is the tool, connector, prompt or model call the interpreter saw return the outage. An agent in between keeps the innermost call. A timeout names the outside call the attempt was waiting on, tracked across agent calls and `parallel` arms.
- **`message`** is the runtime's text with every secret the trace redacts replaced.
- **Record and replay:** a failure is recorded with its kind and call, so a replayed fallback reads the same `Failure`. A trace from before replays a caught outage as `Tool`, with one warning.
- **Narrowed by refusal:** native code refuses a fallback that reads the failure by name (FV-2), and `Failure` has no JSON form until the contract publishes it (FV-3). Both widenings are on the roadmap.
- **Docs:** the book's errors chapter ("Telling failures apart") and the grammar reference.
- **Tests:**
  - parser: both forms;
  - checker: the proposal's program, field types, exhaustive kinds, a kind against another type, a program's own `Timeout` variant, the binding's scope, no constructor, and no JSON form;
  - interpreter: each kind, its call, a timeout's call, through an agent and retries, redaction, replay, and old traces;
  - native: the refusal by name.

**Decisions.**
- **Kind names are patterns only, and yield to the program's own names**, as `Conflict`'s `Deleted` does. A built-in that took `Timeout`, `Tool` or `Model` from every program would break programs that already use those names. No expression needs a kind, because only a caught outage makes a failure.
- **The interpreter names the call.** A model adapter's error names the provider, not the prompt the program wrote, so the runtime alone cannot say which call failed. Tagging the outage where the program's call returns it gives the declared name on every path.

**Found and strengthened.**
- **A tool that echoed a `Secret` argument in its error:** the trace had the text replaced, but the program received it unchanged and printed it when the error went uncaught. The error is now scrubbed where the tool returns it, so it never reaches the program, its logs or `failure.message`. The secrets test pinned the old behaviour and now requires the scrubbed error.
