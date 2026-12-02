# The fallback sees which failure happened: `else failure -> ...`

**Status:** proposal, 2026-11-28; built without objection from frontend development. FV-1, FV-2 and FV-3 built 2026-12-02 (see "As built").
**Owner:** backend (Claude Code, Windows session, from FV-1, 2026-12-02; proposed by the Mac session, which handed it over).
**Roadmap:** "The fallback sees which failure happened" under `try ... else` in [backend-ai-roadmap](../backend-ai-roadmap.md); parent [recoverable failures](recoverable-failures.md).

## The problem

`try ... else` gives a fallback, but the fallback cannot tell what went wrong. A search page should say "Search is taking too long, try again" after a timeout, and "Search is unavailable" when the database is down. An agent should retry later after a rate limit, but not after a refused key. Today the program cannot tell these apart, so every failure gets the same message, and the failure's reason reaches only the trace.

## The design, in a realistic program

```corvid
type Results:
    titles: List<String>
    notice: String

tool find_titles(term: String) -> List<String>

agent search(term: String) -> Results:
    return try Results(find_titles(term), "") timeout 2000 else failure -> Results([], notice_for(failure))

agent notice_for(failure: Failure) -> String:
    return match failure.kind:
        Timeout -> "Search is taking too long. Try again in a moment."
        Unusable -> "Search returned something we could not read."
        _ -> "Search is unavailable right now."
```

`else failure -> <fallback>` names the failure the fallback answers. The plain `else <fallback>` form is unchanged, and remains the short form when the reason does not matter.

### `Failure`

A built-in record, the same on every tier:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | `FailureKind` | What failed |
| `call` | `String` | The tool, connector or prompt that failed, by its declared name |
| `message` | `String` | The runtime's message, with any secret the call carried replaced by `<redacted>` |

`FailureKind` is a built-in enum with one variant per kind of outage the one outage rule (`RuntimeError::is_outage`) already distinguishes:

| Variant | Raised when |
| --- | --- |
| `Tool` | A tool or connector failed |
| `Model` | A model call failed |
| `Database` | A table or database operation failed |
| `Timeout` | A `timeout` expired |
| `Unusable` | An answer or reply did not fit its declared type |

A program matches on it like any enum, so a new kind added later is a compile error at every exhaustive `match`, the hardest-work rule's typed failure.

## Rules

- `failure` is bound only inside the fallback, like a pattern binding in a `match` arm.
- The message is the scrubbed form a trace records: a tool that echoed a secret it was given cannot hand the secret's text to a fallback that might show it to a person or a model.
- Replay serves the recorded failure, kind and call included, so a replayed run takes the same branch of the fallback. Failures are recorded with their kind from this slice on. A trace written before it replays a caught failure as `Tool`, and the replay warns once.
- Cost analysis is unchanged: the fallback is one path, as before.

## Simpler spellings considered

- `else (failure) -> ...` adds parentheses that say nothing a first-time reader needs; one name before `->` already reads as "the failure, then".
- `else as failure: ...` reuses `as` with a meaning it does not have elsewhere in Corvid.
- `catch failure -> ...` is a second keyword for the clause `else` already introduces.
- Binding a name implicitly (`else -> failure.message`) hides where `failure` came from, against "no hidden" and "plain words".

`else failure -> expr` reads as "otherwise, given the failure, this", and reuses the `name -> expr` shape of a `match` arm.

## Across the tiers

- **Backend:** a route answers each kind of outage with the right status and message (504 for `Timeout`, 502 for `Tool`), from one place.
- **Frontend:** a screen's loader shows a message that matches what happened, and the published contract carries `FailureKind`, so a client renders the same notices.
- **AI:** an agent's tool call gets the failure as a typed value, so an assistant can decide to retry a `Timeout` and stop on `Unusable`, through declared actions. `Failure` holds no secret, so it is safe to pass to a model.

## Slices

- [x] FV-1. Parser, checker and interpreter: `else name -> expr`, `Failure` and `FailureKind`; failures recorded with their kind and call, and replayed with them. Built 2026-12-02.
- [x] FV-2. Native code: the held outage carries its kind and call, and the fallback reads them through the runtime. Built 2026-12-02.
- [x] FV-3. The contract publishes `Failure` and `FailureKind` for clients. Built 2026-12-02.

## Not in scope

- A failure the program raises itself. `Err` already does that, and stays the way to fail on purpose.
- Bugs and decisions: they are never caught, so they never become a `Failure`.

## As built (FV-1, 2026-12-02)

- **One list of kinds.** `FailureKind` lives in `corvid-trace-schema`, beside the trace that records it, and `corvid-ast` re-exports it. The runtime's outage rule now returns a kind (`RuntimeError::outage_kind`, `InterpErrorKind::outage_kind`), and `is_outage` is "has a kind", so a failure cannot be an outage without a kind or the other way round.
- **The kinds are patterns, not names in scope.** `Tool`, `Model`, `Database`, `Timeout` and `Unusable` resolve as `FailureKind` cases only in a `match` pattern, and only when the program declares no variant of that name, the precedent `Conflict`'s `Deleted` set. A program that already has a `Timeout` variant keeps it. No expression builds a kind, because only a caught outage makes a failure.
- **`call` names the call the interpreter saw fail.** `eval_call` tags an outage coming out of a tool, connector, prompt or model call with that call's declared name; an agent in between keeps the innermost call. A timeout names the outside call the attempt was waiting on, shared across agent calls and `parallel` arms. When an attempt expires before any call starts, `call` is empty. A database failure names its database.
- **The message is scrubbed where the failure starts.** A failing tool that echoed a `Secret` argument returns its error with that text replaced, not only in the record, so an uncaught error printed or logged holds no secret either. The fallback's message also has every secret the run's trace redacts (`Tracer::redact_text`) replaced.
- **Recorded and replayed with kind and call.** `recorded_failure` writes `__corvid_failure_kind__` and `__corvid_failed_call__`; a trace written before them replays a caught outage as `Tool`, with one warning.
- **Narrowed, by refusal:** native code refuses a fallback that reads the failure by name (`FailureValueNotNative`, FV-2), and a `Failure` has no JSON form until the contract publishes it (FV-3). Both are on the roadmap.

## As built (FV-2, 2026-12-02)

- **The held outage carries what a fallback reads.** Every native failure site gives the held outage its kind (from the one outage rule for a runtime error, `Unusable` for an answer or reply that never fits), the call by its declared name, and the runtime's message with every secret the trace redacts replaced. A cancellation holds none, which is how the slot tells it from an outage.
- **One read, before the clear.** The `try` expansion binds the failure with `IrOutage::Failure` just before it clears the slot, and only when the fallback reads it. The runtime builds the record from the held outage through the decode plan of the native record, as `find_regex` builds a `RegexMatch`, with the variant written by the public JSON mapping's own `variant_json`.
- **`Failure` is an ordinary record natively, and `FailureKind` an ordinary sum type,** rewritten before ownership analysis as `JsonError` and `RegexMatch` are, so field reads, `match` on the kind and reference counting need nothing new. The leak detector runs on the parity tests.
- **Parity:** a tool failure and a timeout give the same kind, call and message on both tiers. An answer that does not fit is `Unusable` natively; the interpreter's message for it differs in wording, so the parity test compares kind and call there.

## As built (FV-3, 2026-12-02)

- **Sent, never read.** A `Failure` has a JSON form a route, a reply or `to_json()` can send, `{"call", "kind", "message"}` with the kind an ordinary unit variant. `from_json` and a request body refuse it: only a caught outage makes one.
- **One declaration.** `corvid_public_json::failure_decl` and `failure_kind_decl` are the record and the sum type the encoder writes.
- **Published like `Segment`.** When a program writes either type, the application contract lists `Failure` and `FailureKind` among its types (`builtin_failure`). OpenAPI, the TypeScript client and the Kotlin, Swift and Python SDKs then generate them as they generate any declared record and sum type, with nothing special-cased per generator.
