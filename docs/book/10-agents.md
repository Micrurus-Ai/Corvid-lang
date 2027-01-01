# Agents

Every `corvid`-tagged block compiles through the real driver in CI.

## What an agent is

An agent is a Corvid function that composes prompts and tools, has an
inferred or declared effect row, and is the unit of execution that
`corvid run` and `corvid build` operate on.

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

prompt summarize(text: String) -> String uses llm_call:
    "Summarize: {text}"

agent main(ticket: String) -> String:
    summary = summarize(ticket)
    return summary
```

## Your first agent in the reading list

Open shelf 2 and choose **Suggest a title**. The task is to recommend a different book for that shelf. To run the exercise with repeatable answers, follow the [packaged reading-list trial](19-browser-views.md#try-a-typed-suggestion).

The reading-list authoring prototype takes a shelf and returns a suggestion. This excerpt uses the `Shelf`, `BookSuggestion`, `recommend` and `lookup_shelf` declarations from the example application linked below.

```corvid-fragment
agent suggest_title(shelf: Shelf) -> BookSuggestion:
    title = ask recommend(shelf.title)
        allow lookup_shelf once
        within 30 seconds

    return BookSuggestion(shelf, title)
```

The model may suggest a title immediately or read one title from the shelf snapshot. A missing shelf, a second lookup, or a blank suggestion ends the operation with an error. Both model calls and the optional lookup share the deadline. The app shows the proposed title in an editable preview. The shelf changes when the reader chooses **Apply suggestion**.

The compiler accepts this form directly. In `examples/book_suggestions`, run `corvid check` and `corvid build src/main.cor --target web`. The named prompt takes two strings (the input and lookup context) and returns a record whose `action` is `Suggest(String)` or `Lookup(Int)`. The allowed lookup accepts an integer and returns `Result<String, String>`. The enclosing agent's concise return type names the success value. Its callers receive a `Result` and can handle lookup failures. With an explicit `Result` signature, write ordinary `Ok` and `Err` returns. [Native agent and form route](../../examples/book_suggestions/src/main.cor)

Edit the prototype and run `python scripts/prototype_reading_list_ask.py --write` from the checkout root. Run it without `--write` to check that the generated application matches. The generated agent exposes errors through `Result<BookSuggestion, String>`. The preview also keeps the lookup context for replay. This older generator preserves the traced reading-list fixture. [Prototype](../../examples/reading_list/suggest_title.cor.in) and [runnable application](../../examples/reading_list/src/main.cor)

## Annotations

Annotation arguments are dimensional constraint values —
`@budget($0.50)`, `@max_steps(10)`, `@max_wall_time(30)`:

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

prompt classify(ticket: String) -> String uses llm_call:
    "Classify this ticket: {ticket}"

@budget($0.50)
@max_steps(10)
@max_wall_time(30)
@replayable
agent handle_ticket(ticket: String) -> String:
    return classify(ticket)
```

Each annotation produces a compile-time or runtime guarantee:

- `@budget($X)` — composed cost across the agent's call graph cannot
  exceed `$X`. The compiler refuses (error E0250) if the static
  worst case is over.
- `@max_steps` / `@max_wall_time` — runtime limits enforced by the
  agent runner (wall time in seconds).
- `@replayable` — the agent's run is recorded as a deterministic
  trace; replay reproduces it byte-for-byte.

- `@retry(max_attempts: 3, backoff: exponential 250)` — the
  agent-side default retry policy for durable jobs executing this
  agent (`backoff` takes `linear` or `exponential` with a
  milliseconds base; an enqueue-time `--max-retries` takes precedence).
- `@idempotency(key: order_id)` — names the agent PARAMETER whose
  value derives the durable job's idempotency key. The checker
  verifies the name matches a declared String or Int parameter.

Both compile into the agent's IR metadata. A durable action run in
`corvid serve` follows `@retry`: a run that does not finish (a provider
down, a runtime error) is tried again after its backoff, up to
`max_attempts` in all, its journal sparing every call an earlier attempt
made. A declared error result is the action's answer and is not retried.
`corvid jobs enqueue` takes its retries from `--max-retries`, else from
the agent's `@retry` when `--source` names the program, else none: a job
never repeats work no one chose to repeat.

### Retiring a declaration

When a tool, prompt, agent or action is replaced but must keep working
while its callers move, mark it `@retired` with why and what to use
instead:

```corvid
tool fetch_card(id: Int) -> String

@retired("call `fetch_card` instead, which reads the card by its id")
tool fetch(id: Int) -> String

agent show(id: Int) -> String:
    return fetch(id)
```

Checking this program warns at `fetch(id)`: `fetch` is retired, with the
reason.

- Each call is a warning, `W0210`, at the call, naming the declaration
  and the reason. It never stops a build: a retired declaration still
  works until someone removes it.
- The reason is required. A retirement without one leaves the reader
  stuck.
- A tool or a prompt takes `@retired` alone; an agent or an action takes
  it among its other annotations.
- A retired declaration calling another retired one is not warned, so a
  library can retire a whole family at once.
- Calls through an import are warned the same way, so a package can tell
  every program that uses it what changed.
- A retired action's reason reaches every tier from that one line: the
  application contract carries it as the action's `retired` string, the
  generated TypeScript client marks the action's method `@deprecated`, so
  an editor strikes through each call, and an assistant offered the action
  reads the reason in its description.

## Parallel arms

`parallel:` runs two or more calls CONCURRENTLY and joins when all
complete — each arm's name binds after the block (compiled in CI):

```corvid
agent fetch_weather(city: String) -> String:
    return "sunny in " + city

agent fetch_news(city: String) -> String:
    return "quiet in " + city

agent brief(city: String) -> String:
    parallel:
        weather = fetch_weather(city)
        news = fetch_news(city)
    return weather + " / " + news
```

The governance is what makes this Corvid's: arm COSTS SUM into the
enclosing `@budget` (both are paid — parallelism hides latency,
not money); each arm's trace events buffer and flush IN ARM ORDER
at the join, so the recorded trace reads like sequential execution
and `corvid replay` reproduces the run deterministically; failures
are arm-ordered too (the first failed arm by position, not by
completion time). Each arm must be a single call — wrap richer
logic in an agent. Streams, racing, and cancellation are
post-v1.0.

Two arms that read one stream share its items: each item goes to one
of them, and timing decides which. The compiler warns (`W0903`),
because the answer may differ from run to run. To give both arms every
item, read the stream into a list before the block. If the arms are
meant to share the work, leave it as it is. The warning follows a stream
by its name, by another name given to it and by a record's field. It does
not yet see one inside a whole record or list handed to an arm.

## Calling other agents

```corvid
effect llm_effect:
    cost: $0.01
    latency: medium
    confidence: 0.9

prompt rewrite(input: String) -> String uses llm_effect:
    "Rewrite cleanly: {input}"

agent inner(input: String) -> String:
    return rewrite(input)

agent outer(input: String) -> String:
    inner_result = inner(input)
    return inner_result
```

Calling an agent inside another agent composes effect rows and budgets.
The outer agent's `@budget` must cover the inner agent's worst case.

## Loop bounds

Use `for … in` to visit each item in a list.

```corvid
agent drain(work_items: List<Int>) -> Int:
    completed = 0
    for item in work_items:
        completed = completed + 1
    return completed
```

Production agents that loop over model calls should declare
`@max_steps` / `@max_wall_time` bounds.

## Durability

Agents tagged `@replayable` and run via the durable job runner survive
process restart. Their step checkpoints, tool-call results, and
approval-wait state persist. See **[Jobs](/docs/jobs)** for the
runner story.

Every model and tool call in a durable job is journaled. When a job runs
again, as a job resumed after a failure or an approval does, from the
start, each call it already made is answered from its journal: no paid
model call and no tool with a side effect is repeated. A call is matched
by what it is and how many identical calls came before it, so the same
tool called twice with the same arguments gets its own two results back.
A call answered from the journal reached no provider, so it costs nothing
in the run's spending: its usage event reads $0, marked `journaled`, and
spending totals over every run of a job count each call once. It still
counts toward the agent's `@budget` at what it first cost, so the whole
job stays within its budget however many times it runs.
A streamed prompt is journaled whole when its stream ends, and a job that
runs again receives the same chunks; a stream that fails part-way records
nothing, so the next run asks again. A secret read or a random token is
never journaled.

The same holds for every other call to a model: `embed`, `speak`, `draw`,
`transcribe`, `rerank` and a call to an imported model file are each
journaled, and so is a streamed connector call. A job that fails after
one of them and runs again asks no provider for it a second time. The
answer comes back from the journal as it was given: an embedding's numbers
to the bit, a picture's or a recording's bytes unchanged. A transcript and
a streamed connector call are journaled whole when the stream ends; one
that failed, or that the program stopped reading, records nothing and is
made again. The journal holds each answer in full, so a job that draws
large pictures keeps them in the queue's database with its other rows. A
tokenizer runs in-process in microseconds and is not journaled.

A read or a write of your tables is answered the same way. A write an
earlier attempt finished is not made again: `Invoice.add(...)` answers the
row it stored then, with the same number and revision, and a write that
was refused answers the same conflict. A read an earlier attempt finished
answers the rows it returned then, so the job takes the path it took
before; a read it had not reached sees the table as it is now. A job that
adds a row, fails at a later step and runs again leaves one row.

A write's record is not kept in the queue. It is a row of a small table,
`corvid_job_writes`, in the same database as the table written, and it
commits in the same transaction as the write. So a job stopped at any
moment, its process killed included, has the row and its record or
neither, on SQLite and on PostgreSQL. A write outside an `atomic:` block
runs in a transaction of its own for this; a write inside a block is
recorded with the block, together with the reads the block made before it,
and a block that was undone leaves no record. A record names the queue as
well as the job, so several queues may write to one database, and a new
queue beside a database that was kept starts fresh. The record table is made the
first time a job writes to a database. If it cannot be made or written,
the write is not kept and the job fails, naming the table.

Two things are not covered yet. A finished job's rows in
`corvid_job_writes` are not removed. And a row that holds a fresh random
token is a different row on each attempt, so it is written again.

## Examples in the wild

The reference apps under `examples/backend/` ship canonical agent
shapes. Read them.

## Returning a stream

An agent can produce elements with `yield` or forward an existing stream with `return`. A caller iterates over either stream in the same way.

```corvid
agent numbers() -> Stream<Int>:
    yield 2
    yield 5

agent forwarded() -> Stream<Int>:
    return numbers()
```
