# Errors and Result

Every `corvid`-tagged block compiles through the real driver in CI;
Planned blocks name the slice that implements them.

## The two kinds of failure

Corvid distinguishes:

- **Recoverable failures** — represented as `Result<T, E>`. Callers
  propagate with `?` or retry with `try … on error retry …`.
- **Unrecoverable failures** — runtime traps (integer overflow,
  division by zero, out-of-range indexing). They abort the agent run
  with a typed error, and replay reproduces them deterministically.

## `Result<T, E>` and `?`

Construct with `Ok(x)` / `Err(e)`. Postfix `?` unwraps an `Ok` or
propagates the `Err` early to a caller whose return type is itself a
`Result`:

```corvid
agent check_amount(amount: Float) -> Result<Float, String>:
    if amount > 100.0:
        return Err("amount exceeds the auto-approve limit")
    return Ok(amount)

agent apply_fee(amount: Float) -> Result<Float, String>:
    approved = check_amount(amount)?
    return Ok(approved + 2.5)
```

The executing stdlib surfaces use the same envelope: `json_parse`
returns `Result<JsonValue, String>`, typed decoders return
`Result<T, String>`, and malformed input flows through `?` instead of
crashing (see [Talking to the outside world](./18-talking-to-the-outside-world.md)).

## Retrying a fallible call

The `try … retry` expression wraps any call with bounded retries and
mandatory backoff (base delay in milliseconds):

On its own, `try … retry` applies only to `Result`- or `Option`-typed
expressions. An `Err`, a `None` and an outage each earn another
attempt; a final `Err` or `None` is the result:

```corvid
effect flaky_effect:
    cost: $0.001
    reversible: true

tool fetch_remote(id: String) -> Result<String, String> uses flaky_effect

agent robust(id: String) -> Result<String, String>:
    value = try fetch_remote(id) on error retry 3 times backoff exponential 250
    return value
```

## Falling back when the outside world fails

A database that is down, a tool that fails and a model call that
returns nothing usable are expected events. `try … else` gives the
expression a value to use instead:

```corvid
effect catalog_read:
    cost: $0.001
    reversible: true

tool find_titles(term: String) -> List<String> uses catalog_read
tool lookup_cover(isbn: String) -> String uses catalog_read

agent search(term: String) -> List<String>:
    return try find_titles(term) else ["Search is unavailable, try again"]

agent cover(isbn: String) -> String:
    return try lookup_cover(isbn) on error retry 2 times backoff linear 100 else "no-cover.png"
```

The body may be any type, and the fallback must be the same type. Only
an outage is caught: a tool, a model, a database or a provider that
failed, an answer that does not fit its declared type, an expired
`timeout`, or a question with no
[recorded answer](../reference/recorded-answers.md#handling-a-question-nobody-recorded)
in a project that answers from recordings. A bug (an overflow, an index out of range) and a decision (a
denied approval, an exceeded budget) still stop the run, so a fallback
can never hide one. The failure may happen any number of calls inside
the body; with `retry`, the body runs again before the fallback is used.

A value that breaks its field's rule is a bug in this sense. With
`row: Int where between(1, 40)`, building `Seat(99)` stops the run, and a
`try … else` around it does not catch it. When the value comes from
outside and may break the rule, ask the rule first:
`Seat.row.check(value)` gives a `Result` to `match` on. See
[Ask a rule before storing](05-types.md#ask-a-rule-before-storing).

Compiled programs catch outages from tool, connector and prompt calls
the same way, `match` arms and guards included. A `try` that can reach
a failing call inside a lambda runs on the interpreter for now, and
`corvid build` names which one.

### Telling failures apart

`else failure -> …` names the failure the fallback answers, so the
fallback can say what happened:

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

`failure` is a built-in `Failure` record, bound only inside the
fallback:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | `FailureKind` | `Tool`, `Model`, `Database`, `Timeout` or `Unusable` |
| `call` | `String` | The tool, connector, prompt or model call that failed, by its declared name; for a timeout, the call it was waiting on |
| `message` | `String` | The runtime's message, with every secret replaced by `<redacted>` |

A `match` on `failure.kind` must cover every kind or end with `_`, so a
kind added later points at every match that has to handle it. If your
program already has a variant named `Timeout` (or another kind's name),
that name keeps meaning your variant. A replay reads the same
`Failure` the recorded run did, kind and call included.

Compiled programs read the same `Failure`. A route or a reply can send
a `Failure` as it is: it crosses JSON as `{"call", "kind", "message"}`,
its kind an ordinary variant, and the application contract publishes
both types, so every client renders the same notice for each kind. Only
a caught outage makes a `Failure`, so none is read from JSON.

## Timeouts

Any call can hang; `timeout` bounds it:

```corvid-fragment
data = try slow_fetch(id) timeout 2000
value = try fetch_remote(id) timeout 500 on error retry 3 times backoff linear 100
```

`timeout <ms>` bounds EACH attempt, and expiry counts as a retryable
error — so timeout and retry compose: the second form gives every
attempt half a second and retries up to three times. A timeout
clause also lifts the Result/Option restriction: any expression can
carry one, since any call can hang. Expiry without a retry clause
propagates as a runtime error naming the bound
(`timed out after 500ms`). A timeout fires where the attempt waits, at a
tool, connector or prompt call, and never in the middle of computation
between calls, in `corvid run` and in compiled programs alike. A call
given up on is not stopped midway: it finishes in the background, and
its answer is discarded.

When timed `try`s nest, the nearer deadline fires and belongs to the
`try` that set it: an outer `try`'s timeout is caught by the outer
`try`, never by one inside it.

## Circuit breakers

A tool can declare a breaker threshold:

```corvid-fragment
tool flaky_api(q: String) -> Result<String, String> breaker 5 uses net_call
```

After 5 CONSECUTIVE failures (runtime errors or `Err` results), the
breaker opens: further calls refuse immediately with an error naming
the breaker, instead of hammering a downed dependency. A success
resets the count. Breakers are run-scoped by design — a wall-clock
cooldown would make replays nondeterministic, and the trace already
records each refusal as an ordinary event.

## Branching on errors

`match` destructures a Result — branching on WHICH error occurred
is first-class (compiled in CI):

```corvid
agent check_amount(amount: Float) -> Result<Float, String>:
    if amount > 100.0:
        return Err("over limit")
    return Ok(amount)

agent describe(amount: Float) -> String:
    return match check_amount(amount):
        Ok(v) -> "approved: " + v.to_string()
        Err(msg) -> "rejected: " + msg
```

The method shorthands cover the common cases without a full
`match`: `unwrap_or(default)` on both envelopes, `is_ok`/`is_err`
and `is_some`/`is_none` for inspection, `ok_or(err)` to convert an
`Option` into a `Result`, and `map_err(e -> ...)` to rewrap
the error side (`Ok` passes through untouched — the lambda runs
only on `Err`). All compiled in CI:

```corvid
agent summarize(s: String) -> String:
    n = s.parse_int().unwrap_or(0)
    tagged = s.parse_int().map_err(e -> "bad input: " + e)
    if tagged.is_err():
        return "fallback used: " + n.to_string()
    return n.to_string()
```

## Typed error enums

Sum types and `match` make typed error enums fully usable — declare
the failure shapes, return them in `Err`, and branch on exactly
which one occurred (compiled in CI). The stdlib's `Result<_,
String>` convention predates these and migrates surface-by-surface.

```corvid
choice RefundError:
    InvalidAmount(amount: Float)
    CustomerNotFound(id: String)
    OverDailyLimit

agent refund_check(amount: Float) -> Result<Float, RefundError>:
    if amount <= 0.0:
        return Err(InvalidAmount(amount))
    if amount > 1000.0:
        return Err(OverDailyLimit)
    return Ok(amount)

agent explain(amount: Float) -> String:
    return match refund_check(amount):
        Ok(v) -> "refunding " + v.to_string()
        Err(InvalidAmount(a)) -> "invalid amount: " + a.to_string()
        Err(CustomerNotFound(id)) -> "no such customer: " + id
        Err(_) -> "over the daily limit"
```

Exhaustiveness over NESTED patterns is conservative in v1: arms
like `Err(InvalidAmount(_))` don't compose into full `Err`
coverage, so a nested match ends with an `Err(_)` catch-all.

## A route or an action that returns an error

An action declared `-> Result<T, E>`, or a route declared
`-> json Result<T, E>`, that returns `Err(...)` ran and refused. The
server says so in the status: `422`, or `409` when `E` is a
`Conflict` (the stored row had moved on). The body is the value
returned, `{"tag": "err", "err": ...}`, so a caller can read the
error from it. An `Ok` is answered `200` with `{"tag": "ok", "ok": ...}`.

```corvid
type Move:
    card: Int
    to: String

traces: none

server board:
    timeout: 30s
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much")
        return Ok(path.amount)

    route GET "/claim/{card: Int}" -> json Result<Move, Conflict<Move>>:
        if path.card > 2:
            return Err(Taken(Move(path.card, "Done")))
        return Ok(Move(path.card, "Doing"))
```

`GET /spend/5` is answered `200`, `GET /spend/50` `422` and
`GET /claim/3` `409`, on `corvid serve` and on a built server alike.
A browser that asks for the answer as a page is shown the error's own
words with the same status. The author writes nothing for this: the
status comes from the declared error type, which the compiler knows.

Those words are the text you returned, or for a case of an error type,
its name and the text it holds: `BadPhone("too short")` is shown as "Bad
phone: too short", and `ShiftFull(3)` as "Shift full." A conflict says
what happened: "Someone changed it first." To say more, return a
`String`, or draw the page yourself in a route that answers `html`.

Everything that describes the app says the same, because it reads the
same rule:

- **The application contract** (`corvid contract app`) gives each such
  route and action its `returned_error_status`, `422` or `409`.
- **The OpenAPI document** (`corvid contract openapi`, and
  `/openapi.json` on `corvid serve`) lists `200` with the `Ok` case,
  `{"tag": "ok", "ok": ...}`, and the error's status with the `Err` case,
  `{"tag": "err", "err": ...}`. A route or an action that cannot return
  an error lists neither status.
- **The generated clients** read that answer as the typed `Err`, not
  as a failure. In TypeScript the call resolves to the `Err`
  (`if ("err" in answer) ...`); in Python it returns the `Err` value.
  Any other refusal, such as input that does not fit (`400`) or a
  caller who may not (`403`), is thrown: a `CorvidError` in TypeScript,
  a `CorvidHTTPError` in Python.

One error is not returned to a client as an `Err`: the built-in
[`Refused`](05-types.md#ask-a-rule-before-storing), which the server
answers `400`, as it answers any refused input. The clients type such a
call as its `Ok` alone, and throw the refusal. `error.refused` lists each
refused value, whether the server or the action refused it, so one
handler shows every sentence beside its field:

```ts
try {
  const answer = await api.add_person(name);
  show(answer.ok);
} catch (error) {
  if (!(error instanceof CorvidError) || error.refused.length === 0) throw error;
  for (const { path, message } of error.refused) showBeside(path, message);
}
```

In Python it is `except CorvidHTTPError as error`, then
`for refused in error.refused`, with `refused.path` and
`refused.message`. The list is empty for any other error.

A case of an error choice can name its own status:

```corvid
type LendError:
    @status(404)
    | NotFound
    @status(503)
    | CatalogueDown
    | Banned
```

The same error is written with `choice`, which lists its options without
a bar. An option that carries data names it, as `Lent` does here:

```corvid
choice DeskError:
    @status(404)
    Missing
    @status(409)
    Lent(to: String)
```

For `LendError`, a route or an action that returns `Err(NotFound)` is answered `404`,
`Err(CatalogueDown)` `503`, and `Err(Banned)`, which names none, `422`.
The body is the same `{"tag": "err", ...}` in every case. OpenAPI lists
each status, and the generated clients read each as the typed `Err`,
telling the cases apart by the body, not by the status. A case may name a
status from `400` to `599`, other than `401` and `407`. Any other is the
error `E0749`. A case can't set a header yet, so a `429` or `503` is sent
without `Retry-After`.

## Runtime traps

Integer overflow, division by zero, and modulo by zero are checked in
every build mode and trap with a typed runtime error — there is no
saturating or wrapping mode. Out-of-range list indexing traps at
runtime. Traps abort the agent run; the durable job runner records
the trap and the trace, and replay reproduces it deterministically.

Use `Result` for everything the caller could reasonably handle: LLM
output of unexpected shape, network failures, malformed user input.
Traps are for states the program must never reach.
