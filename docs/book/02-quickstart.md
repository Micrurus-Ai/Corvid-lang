# Quickstart

Run a Corvid application with an AI step, offline and with no account, replay it, then ask a new question and connect a real model. You can complete the first two steps with nothing but the `corvid` binary.

## Step 1 — Make a project and run it

```sh
corvid new hello
cd hello
corvid run
```

```text
Hello, Corvid! It is 2026-12-03T12:51:41.023Z
Summary: The report is due Friday, and you also need to call the bank and buy milk.
```

The starter in `src/main.cor` greets you, then asks a typed prompt to summarize some notes:

```text
type Summary:
    text: String
    urgent: Bool

prompt summarize(notes: String) -> Summary:
    """
    Summarize these notes in one sentence and say whether anything is urgent: {notes}
    """
```

No model was called. The project's `corvid.toml` says where answers come from:

```toml
[models]
answers = "recorded"
```

`recorded` answers each model call from `answers/`, here `answers/summarize.jsonl`, which holds the question the prompt asked and its typed answer. The answer is decoded through the prompt's return type, `Summary`, exactly as a live model's would be, so `summary.text` and `summary.urgent` are checked by the compiler either way.

The scaffolded `corvid.toml` also declares the security boundaries from day one: `[io] root = "."` confines file access to the project directory, and `[http] allow = []` fails HTTP egress closed until you name trusted hosts.

Every run is recorded. List the runs, then replay the last one while the source is still in place, replacing `TRACE_PATH` with the path from the list's last column:

```sh
corvid trace list
corvid replay TRACE_PATH
```

The replay prints the same greeting with the **same timestamp**, because it reads the clock result the first run recorded.

The starter also holds a test of its AI step, `notes_with_a_deadline_are_urgent`. Run it:

```sh
corvid test
```

It answers the prompt from the same recorded answers, so it needs no key and passes the same way on every machine.

## Step 2 — Ask a different question

In `src/main.cor`, change the notes, for example `Buy milk.` to `Buy bread.`, and run again:

```sh
corvid run
```

The run stops and shows the question it has no recorded answer for, with a line to paste that answers it. It never guesses an answer or quietly calls a model. You have two ways forward:

- paste that line into `answers/summarize.jsonl` and write the answer you want in it (the [recorded answers reference](../reference/recorded-answers.md) has the format for every type);
- record a real model's answer, as in Step 3; or
- let a model on your own computer answer whatever nobody recorded, with no key: add `unrecorded = "ollama:<name>"` under `[models]` in `corvid.toml`, naming a model [Ollama](https://ollama.com) has. When Ollama is running, the message gives the line with a model's name in it, and `corvid new` writes it into a new project. A recorded answer is still used first. See [a local model for what nobody recorded](../reference/recorded-answers.md#a-local-model-for-what-nobody-recorded).

A running application will meet questions nobody recorded. To keep going instead of stopping, give the call a fallback with `try ... else`: see [handling a question nobody recorded](../reference/recorded-answers.md#handling-a-question-nobody-recorded).

## Step 3 — Connect a model

Set a provider's key and name one of its models, then record the model's answer. With an Anthropic key:

```sh
export ANTHROPIC_API_KEY=your-key
export CORVID_MODEL=claude-haiku-5-5
corvid run --live --record
```

In PowerShell use `$env:ANTHROPIC_API_KEY = "your-key"` and `$env:CORVID_MODEL = "claude-haiku-5-5"`. With an OpenAI key, set `OPENAI_API_KEY` and one of OpenAI's model names. A key alone does not choose a model: Corvid never picks which model you pay for.

The model answers, and its answer is written to `answers/summarize.jsonl`, so the next `corvid run` answers offline again. To ask the model on every run, change `answers = "recorded"` to `answers = "live"` in `corvid.toml`. `corvid run` then prints which provider and model answered. To pick a model, set `CORVID_MODEL`. For an OpenAI-compatible local server, use `CORVID_MODEL=openai-compat:http://127.0.0.1:PORT/v1:MODEL`.

## Step 4 — Read a real file (the executing-I/O surface)

The example above is an LLM call. Corvid also ships executing-I/O
surfaces — HTTP, JSON, SQLite, and file I/O — that run real I/O
through the Corvid interpreter without any Python glue.

The simplest is `io_read_text`: read a UTF-8 file from disk. The
`corvid new` scaffold wrote `[io] root = "."` to your `corvid.toml`,
which confines every executing file-I/O call to the project directory.
Path traversal (`..` escapes) is refused at the runtime boundary.

Create a small data file:

```sh
printf '%s' 'Corvid ships a typed effect system.' > note.txt
```

In PowerShell use `Set-Content -NoNewline note.txt 'Corvid ships a typed effect system.'`. Edit `src/main.cor` to read it:

```corvid
import "std:io" use io_read_text

agent main() -> Result<String, String>:
    file = io_read_text("note.txt")?
    return Ok(file.contents)
```

Run it:

```sh
corvid run src/main.cor
```

Output:

```text
Ok("Corvid ships a typed effect system.")
```

What you just got, with zero glue:

- The `[io] root = "."` boundary in `corvid.toml` confined the read
  to your project directory.
- `io_read_text("../etc/passwd")` would return an `Err` value with a
  structured diagnostic naming the offending path AND the configured
  root — a refusal your program observes, not a crash.
- `io_read_text` returns `Result<FileReadEnvelope, String>`: a missing
  file or a policy refusal is an Err VALUE the `?` propagates (or you
  `match` on); malformed argument shapes are still compile-time errors.
- A `@deterministic` agent calling this would be a typecheck error.
- A replay run refuses `io_write_text` calls — the filesystem is
  provably untouched.

See [`stdlib/io.md`](../reference/stdlib/io.md) for the full reference.
For the HTTP + JSON + SQLite story end-to-end, see
[Talking to the outside world](./18-talking-to-the-outside-world.md).

## Step 5 — Add a dangerous tool, watch the compiler refuse

Replace `src/main.cor` with a version that declares a refund tool and
calls it without approval. The `dangerous` marker on the tool
declaration is the compile-time approve gate; the effect's `trust:`
dimension records the trust tier the call carries (it feeds
`@trust(...)` constraints and runtime approval routing):

```corvid-error E0101
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

effect refund_effect:
    cost: $50.00
    trust: supervisor_required
    reversible: false

prompt summarize(text: String) -> String uses llm_call:
    "Summarize the following in one sentence: {text}"

tool refund(amount: Float, customer_id: String) -> String dangerous uses refund_effect

agent main() -> String:
    article = "The compiler should see what your AI is doing."
    summary = summarize(article)
    return refund(50.0, "cust_123")
```

Check it:

```sh
corvid check src/main.cor
```

The compiler refuses:

```text
[E0101] error: dangerous tool `refund` called without a prior `approve`
    ╭─[src/main.cor:19:12]
    │
 19 │     return refund(50.0, "cust_123")
    │            ────────────┬───────────
    │                        ╰───────────── this call needs prior approval
    │
    │ Help: add `approve Refund(arg1, arg2)` on the line before this call
────╯

1 error(s) found.
```

## Step 6 — Add `approve`, watch it pass

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

effect refund_effect:
    cost: $50.00
    trust: supervisor_required
    reversible: false

prompt summarize(text: String) -> String uses llm_call:
    "Summarize the following in one sentence: {text}"

tool refund(amount: Float, customer_id: String) -> String dangerous uses refund_effect

agent main() -> String:
    article = "The compiler should see what your AI is doing."
    summary = summarize(article)
    approve Refund(50.0, "cust_123")
    return refund(50.0, "cust_123")
```

```sh
corvid check src/main.cor
```

```text
ok: src/main.cor — no errors
```

The last command typechecks the refund example. To execute it you would also need a registered implementation for the refund tool.

To build a whole small application next (a page with a form, data that is kept, sign-in, an approval and a test), continue with [Your first application](21-your-first-app.md). For more on keeping data, see [Tables](20-tables.md); for more on pages, [Browser views](19-browser-views.md).

[Build a reading club](../../examples/reading_club/README.md) to try sign-in, a table and a model call with no key. The page and an assistant use the same action.
